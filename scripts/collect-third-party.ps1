param([Parameter(Mandatory)][string]$Output)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $Output) { throw 'Notices output already exists' }
$metadata = cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw 'cargo metadata failed' }
New-Item -ItemType Directory -Path $Output | Out-Null
$Output = (Resolve-Path -LiteralPath $Output).Path
# Conservative superset: all resolved Windows dependencies, including build tools.
# Link-time dead-code elimination means this is not a claim every crate contributes bytes.
$ids = @($metadata.resolve.nodes.id)
$supplement = Get-Content -LiteralPath "$PSScriptRoot\..\assets\third-party\sources.json" -Raw -Encoding UTF8 | ConvertFrom-Json
$inventory = @()
foreach ($package in @($metadata.packages | Where-Object { $_.id -in $ids -and $_.name -ne 'gpuroute' } | Sort-Object name,version)) {
    if (-not $package.license -and -not $package.license_file) { throw "Missing license declaration: $($package.name)" }
    $root = Split-Path -Parent $package.manifest_path
    $files = @(Get-ChildItem -LiteralPath $root -File -Recurse | Where-Object {
        $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE|OFL)([-_.].*)?$' -or
        ($package.name -eq 'epaint_default_fonts' -and $_.Extension -eq '.txt') -or
        ($package.license_file -and $_.FullName -eq (Join-Path $root $package.license_file))
    })
    $texts = @()
    foreach ($file in $files) {
        $relative = $file.FullName.Substring($root.Length + 1)
        $name = "$($package.name)-$($package.version)\$relative"
        $target = Join-Path $Output $name
        New-Item -ItemType Directory -Path (Split-Path -Parent $target) -Force | Out-Null
        Copy-Item -LiteralPath $file.FullName -Destination $target
        $texts += [PSCustomObject]@{ path = $name; bytes = $file.Length; sha256 = (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash }
    }
    $upstream = @($supplement | Where-Object { $_.name -eq $package.name -and $_.version -eq $package.version })
    if ($package.name -eq 'epaint_default_fonts') {
        $upstream = @($supplement | Where-Object { $_.name -eq 'egui' -and $_.version -eq $package.version })
        $vcs = Get-Content -LiteralPath (Join-Path $root '.cargo_vcs_info.json') -Raw | ConvertFrom-Json
        if ($upstream.Count -ne 1 -or $vcs.git.sha1 -ne $upstream[0].revision) { throw 'Default-font license source revision mismatch' }
    }
    if ($upstream.Count -gt 1) { throw 'Duplicate upstream license manifest entries' }
    if ($upstream.Count -eq 1) {
        foreach ($notice in $upstream[0].files) {
            $source = Join-Path "$PSScriptRoot\..\assets\third-party" $notice.path
            if ((Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash -ne $notice.sha256) { throw 'Upstream license integrity mismatch' }
            $name = "$($package.name)-$($package.version)\$(Split-Path -Leaf $notice.path)"
            $target = Join-Path $Output $name
            New-Item -ItemType Directory -Path (Split-Path -Parent $target) -Force | Out-Null
            Copy-Item -LiteralPath $source -Destination $target
            $texts += [PSCustomObject]@{ path = $name; bytes = (Get-Item -LiteralPath $source).Length; sha256 = $notice.sha256; upstream = $notice.url }
        }
    }
    if (-not $texts.Count) { throw "No pinned license text: $($package.name) $($package.version)" }
    $inventory += [PSCustomObject]@{ name = $package.name; version = $package.version; license = $package.license; authors = $package.authors; source = $package.source; repository = $package.repository; notices = $texts }
}
Copy-Item -LiteralPath "$PSScriptRoot\..\assets\third-party\sources.json" -Destination (Join-Path $Output 'upstream-sources.json')
[PSCustomObject]@{ schema_version = 1; package_version = $metadata.packages.Where({ $_.name -eq 'gpuroute' })[0].version; target = 'x86_64-pc-windows-msvc'; scope = 'Conservative resolved dependency superset including build tools. License alternatives are preserved, not reinterpreted. Windows-installed fonts/OS/driver files are not redistributed.'; packages = $inventory } | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath (Join-Path $Output 'inventory.json') -Encoding UTF8
Write-Output "Collected notices for $($inventory.Count) resolved dependencies"
