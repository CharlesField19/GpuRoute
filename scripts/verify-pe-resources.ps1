param(
    [Parameter(Mandatory)][string]$Exe,
    [string]$Icon = "$PSScriptRoot\..\assets\icon.ico",
    [ValidateSet('1.1.0','1.1.1','1.1.3')][string]$Version = '1.1.3'
)
$ErrorActionPreference = 'Stop'
$data = [IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $Exe).Path)
function U16([int]$At) { [BitConverter]::ToUInt16($data, $At) }
function U32([int]$At) { [BitConverter]::ToUInt32($data, $At) }
$pe = U32 0x3c
if ((U32 $pe) -ne 0x4550 -or (U16 ($pe + 4)) -ne 0x8664 -or (U16 ($pe + 24)) -ne 0x20b) { throw 'Expected x64 PE32+ executable' }
$sectionCount = U16 ($pe + 6)
$sectionStart = $pe + 24 + (U16 ($pe + 20))
$sections = @(for ($i = 0; $i -lt $sectionCount; $i++) {
    $s = $sectionStart + 40 * $i
    @{ rva = (U32 ($s + 12)); size = [Math]::Max((U32 ($s + 8)), (U32 ($s + 16))); raw = (U32 ($s + 20)) }
})
function Offset([uint32]$Rva) {
    foreach ($s in $sections) { if ($Rva -ge $s.rva -and $Rva -lt ($s.rva + $s.size)) { return [int]($s.raw + $Rva - $s.rva) } }
    throw 'PE resource RVA outside section'
}
$resourceRva = U32 ($pe + 24 + 112 + 16)
if (-not $resourceRva) { throw 'No PE resources' }
$root = Offset $resourceRva
function Entries([int]$Relative) {
    $directory = $root + $Relative
    $n = (U16 ($directory + 12)) + (U16 ($directory + 14))
    @(for ($i = 0; $i -lt $n; $i++) {
        $entry = $directory + 16 + 8 * $i
        @{ id = (U32 $entry); child = (U32 ($entry + 4)) }
    })
}
$types = @(Entries 0)
foreach ($required in @(3,14,16)) { if (-not @($types | Where-Object id -eq $required).Count) { throw "Missing real PE resource type $required" } }
$iconType = $types | Where-Object id -eq 3
$images = @()
foreach ($entry in (Entries ($iconType.child -band 0x7fffffff))) {
    foreach ($language in (Entries ($entry.child -band 0x7fffffff))) {
        $leaf = $root + $language.child
        $start = Offset (U32 $leaf)
        $size = U32 ($leaf + 4)
        $sha = [Security.Cryptography.SHA256]::Create()
        try { $images += [BitConverter]::ToString($sha.ComputeHash($data, $start, $size)).Replace('-','') } finally { $sha.Dispose() }
    }
}
$ico = [IO.File]::ReadAllBytes((Resolve-Path -LiteralPath $Icon).Path)
$count = [BitConverter]::ToUInt16($ico,4)
for ($i = 0; $i -lt $count; $i++) {
    $entry = 6 + 16 * $i
    $size = [BitConverter]::ToUInt32($ico,$entry + 8)
    $start = [BitConverter]::ToUInt32($ico,$entry + 12)
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $hash = [BitConverter]::ToString($sha.ComputeHash($ico,$start,$size)).Replace('-','') } finally { $sha.Dispose() }
    if ($hash -notin $images) { throw 'PE icon image does not match existing product ICO' }
}
$info = (Get-Item -LiteralPath $Exe).VersionInfo
if ($info.FileVersion -ne "$Version.0" -or $info.ProductVersion -ne $Version -or $info.ProductName -ne 'GpuRoute') { throw 'PE version mismatch' }
$imports = @()
$importRva = U32 ($pe + 24 + 112 + 8)
if ($importRva) {
    $descriptor = Offset $importRva
    while ((U32 ($descriptor + 12)) -ne 0) {
        $nameStart = Offset (U32 ($descriptor + 12))
        $nameEnd = $nameStart
        while ($data[$nameEnd] -ne 0) { $nameEnd++ }
        $imports += [Text.Encoding]::ASCII.GetString($data,$nameStart,$nameEnd-$nameStart)
        $descriptor += 20
    }
}
[PSCustomObject]@{ machine='x64'; file_version=$info.FileVersion; product_version=$info.ProductVersion; resource_types=@($types.id); matching_product_icon_images=$count; direct_import_dlls=@($imports | Sort-Object -Unique); import_scope='Direct PE imports only; loaded module inventory also includes driver/transitive dependencies. Clean-machine prerequisites require separate validation.' }
