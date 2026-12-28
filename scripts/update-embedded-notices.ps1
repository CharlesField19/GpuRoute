param([Parameter(Mandatory)][string]$WorkDirectory, [switch]$Check)
$ErrorActionPreference = 'Stop'
& "$PSScriptRoot\collect-third-party.ps1" -Output $WorkDirectory
$inventory = Get-Content -LiteralPath (Join-Path $WorkDirectory 'inventory.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$text = New-Object Text.StringBuilder
$null = $text.AppendLine("GpuRoute $($inventory.package_version) - license and third-party notices")
$null = $text.AppendLine('Conservative Windows dependency superset, including build tools. No Windows fonts redistributed.')
$null = $text.AppendLine((Get-Content -LiteralPath "$PSScriptRoot\..\LICENSE" -Raw -Encoding UTF8))
foreach ($package in $inventory.packages) {
    $null = $text.AppendLine("`n===== $($package.name) $($package.version) [$($package.license)] =====")
    $null = $text.AppendLine("Repository: $($package.repository)")
    $null = $text.AppendLine("Authors: $($package.authors -join '; ')")
    foreach ($notice in ($package.notices | Sort-Object path)) {
        $null = $text.AppendLine("--- $($notice.path) ---")
        $null = $text.AppendLine((Get-Content -LiteralPath (Join-Path $WorkDirectory $notice.path) -Raw -Encoding UTF8))
    }
}
$runtimeSources = Get-Content -LiteralPath "$PSScriptRoot\..\assets\third-party\runtime-sources.json" -Raw -Encoding UTF8 | ConvertFrom-Json
foreach ($component in $runtimeSources.components) {
    $source = Join-Path "$PSScriptRoot\..\assets\third-party" $component.path
    if ((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ne $component.sha256) { throw 'Non-Cargo runtime license provenance mismatch' }
    $null = $text.AppendLine("`n===== $($component.name) $($component.version) =====")
    $null = $text.AppendLine("Source: $($component.source)`n$($component.url)`n$($component.scope)")
    $body = Get-Content -LiteralPath $source -Raw -Encoding UTF8
    if ($component.path -like '*.html') {
        # Retain every notice/license word, decode entities, and retain linked URLs.
        # Original official HTML is tracked with its hash for audit.
        $links = @([regex]::Matches($body, 'href="([^"#][^"]*)"') | ForEach-Object { $_.Groups[1].Value } | Sort-Object -Unique)
        $body = [Net.WebUtility]::HtmlDecode(($body -replace '<[^>]*>', "`n"))
        $body += "`nReferenced URLs:`n" + ($links -join "`n")
    }
    $null = $text.AppendLine($body)
}
$content = $text.ToString().Replace("`r`n", "`n")
$target = "$PSScriptRoot\..\assets\third-party\NOTICES.txt"
if ($Check) {
    if ([IO.File]::ReadAllText((Resolve-Path -LiteralPath $target).Path) -cne $content) { throw 'Embedded notices are stale; regenerate and rebuild' }
    Write-Output 'Embedded notices match locked dependency license payload'
} else {
    [IO.File]::WriteAllText([IO.Path]::GetFullPath($target), $content, (New-Object Text.UTF8Encoding $false))
    Write-Output 'Updated embedded notices; rebuild the executable before packaging'
}
