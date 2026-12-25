param([Parameter(Mandatory)][string]$Output)
. "$PSScriptRoot\candidate-common.ps1"
if (Test-Path -LiteralPath $Output) { throw 'Contract output already exists' }
New-Item -ItemType Directory -Path $Output | Out-Null
$Output = (Resolve-Path -LiteralPath $Output).Path
$checks = @()
function Reject([string]$Name, [scriptblock]$Action) {
    $rejected = $false
    try { & $Action | Out-Null } catch { $rejected = $true }
    if (-not $rejected) { throw "Negative contract was accepted: $Name" }
    $script:checks += $Name
}
$d = Get-CandidateDistribution @(1,2,3,4,5,6,7,8,9,10)
if ($d.median -ne 5.5 -or $d.p95 -ne 10 -or $d.n -ne 10) { throw 'Distribution contract failed' }
Reject 'empty distribution' { Get-CandidateDistribution @() }
$text = Join-Path $Output 'identity.txt'
'owned synthetic fixture, NOT acceptance evidence' | Set-Content $text
Reject 'wrong build hash' { Assert-CandidateHash $text ('0' * 64) }
Reject 'missing expected build hash' { Assert-CandidateHash $text '' }
Reject 'non-PE executable rejected' { & "$PSScriptRoot\verify-pe-resources.ps1" -Exe $text }
Reject 'fewer than ten samples rejected' { & "$PSScriptRoot\verify-final-ui.ps1" -Exe unused -ExpectedHash ('0' * 64) -RuntimeDirectory unused -Output unused -Samples 9 }
Reject 'unknown package renderer rejected' { & "$PSScriptRoot\package-candidate.ps1" -Output unused -SmokeBackend invalid }
Reject 'installer refuses host without disposable acknowledgement' { & "$PSScriptRoot\test-installer-disposable.ps1" -Installer unused -ExpectedInstallerHash ('0'*64) -ExpectedExeHash ('0'*64) -OldInstaller unused -ExpectedOldInstallerHash ('0'*64) -Output unused }
Add-Type -AssemblyName System.Drawing
$fixture = Join-Path $Output 'fixture'
New-Item -ItemType Directory -Path $fixture | Out-Null
$bitmap = New-Object Drawing.Bitmap 640,480
try { $bitmap.Save((Join-Path $fixture 'application.bmp'), [Drawing.Imaging.ImageFormat]::Bmp) } finally { $bitmap.Dispose() }
$state = @{ version='1.1.0'; mode='Preview'; scenario='MOCK_CONTROLLER'; scenario_passed=$true; screenshot_saved=$true; rows=5000; error=$null; font='synthetic test font'; adapter='synthetic hardware'; device_type='DiscreteGpu'; frames=3 }
function Save-State { $state | ConvertTo-Json | Set-Content (Join-Path $fixture 'smoke.json') -Encoding UTF8 }
Save-State
$null = Read-CandidateSmoke $fixture 5000 'hardware'
foreach ($case in @(@('rows',100), @('scenario','READ_ONLY_CHECK'), @('mode','Live'), @('version','1.0.3'), @('scenario_passed',$false), @('screenshot_saved',$false), @('font',''), @('error','injected'), @('device_type','Cpu'), @('frames',1))) {
    $key=$case[0]; $old=$state[$key]; $state[$key]=$case[1]; Save-State
    Reject "incorrect smoke $key" { Read-CandidateSmoke $fixture 5000 'hardware' }
    $state[$key]=$old
}
Save-State
Move-Item (Join-Path $fixture 'application.bmp') (Join-Path $fixture 'saved.bmp')
Reject 'missing screenshot bytes' { Read-CandidateSmoke $fixture 5000 'hardware' }
$shell = (Get-Process -Id $PID).Path
$child = Start-Process -FilePath $shell -ArgumentList @('-NoProfile','-NonInteractive','-Command','exit 0') -RedirectStandardOutput (Join-Path $Output 'redirected-success.out') -RedirectStandardError (Join-Path $Output 'redirected-success.err') -PassThru
Wait-CandidateProcess $child 10000
$child = Start-Process -FilePath $shell -ArgumentList @('-NoProfile','-NonInteractive','-Command','exit 7') -RedirectStandardOutput (Join-Path $Output 'redirected-failure.out') -RedirectStandardError (Join-Path $Output 'redirected-failure.err') -PassThru
Reject 'redirected compiler-like nonzero exit' { Wait-CandidateProcess $child 10000 }
$child = Start-Process -FilePath $shell -ArgumentList @('-NoProfile','-NonInteractive','-Command','exit 7') -PassThru
Reject 'GUI-safe checked nonzero exit contract' { Wait-CandidateProcess $child 10000 }
$child = Start-Process -FilePath $shell -ArgumentList @('-NoProfile','-NonInteractive','-Command','Start-Sleep -Seconds 10') -PassThru
$childId = $child.Id
Reject 'bounded wait terminates owned child' { Wait-CandidateProcess $child 50 }
if (Get-Process -Id $childId -ErrorAction SilentlyContinue) { throw 'Timed-out child survived' }
foreach ($script in Get-ChildItem -LiteralPath $PSScriptRoot -Filter '*candidate*.ps1') {
    $parseErrors = $null; $tokens = $null
    $null = [Management.Automation.Language.Parser]::ParseFile($script.FullName, [ref]$tokens, [ref]$parseErrors)
    if ($parseErrors.Count) { throw "PowerShell syntax failure: $($script.Name)" }
}
$workflow = Get-Content -LiteralPath "$PSScriptRoot\..\.github\workflows\release.yml" -Raw
if ($workflow -match 'contents:\s*write|action-gh-release|gh release|workflow_dispatch:.*inputs|tags:' -or $workflow -notmatch 'contents:\s*read') { throw 'Publication must remain disabled' }
$installer = Get-Content -LiteralPath "$PSScriptRoot\..\installer\GpuRoute.iss" -Raw
if ($installer -notmatch 'AppId=\{\{8D6E4A21-3C9B-4E12-9A77-21D9C04E6B11\}\}' -or
    $installer -match '\[InstallDelete\]|\[UninstallDelete\]|\[Registry\]' -or
    @([regex]::Matches($installer, 'Parameters: "--live"')).Count -ne 3 -or $installer -notmatch 'skipifsilent unchecked') { throw 'Installer static identity/safety/launch contract failed' }
& "$PSScriptRoot\test-evidence-contracts.ps1" -Output (Join-Path $Output 'same-build')
[PSCustomObject]@{ status='PASS'; negative_cases=$checks; same_build=(Get-Content -LiteralPath (Join-Path $Output 'same-build\contracts.json') -Raw -Encoding UTF8 | ConvertFrom-Json); distribution='median=5.5 nearest-rank-P95=10 for 1..10'; workflow='read-only, no publication path'; installer='STATIC ONLY; stable effective AppId, explicit live shortcuts, no user-data deletion'; scope='Synthetic contracts only, NOT native installer or OS acceptance' } | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $Output 'contracts.json') -Encoding UTF8
Write-Output "PASS candidate contracts: $($checks.Count) negative cases"
