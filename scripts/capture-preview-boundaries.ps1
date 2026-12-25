param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$ExpectedHash,
    [Parameter(Mandatory)][string]$Output
)
. "$PSScriptRoot\candidate-common.ps1"
Assert-CandidateHash $Exe $ExpectedHash
$Exe = (Resolve-Path -LiteralPath $Exe).Path
if (Test-Path -LiteralPath $Output) { throw 'Boundary evidence already exists' }
New-Item -ItemType Directory -Path $Output | Out-Null
$Output = (Resolve-Path -LiteralPath $Output).Path
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PreviewWindow {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr window);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr wparam, IntPtr lparam);
}
'@
function Capture([IntPtr]$Window, [string]$Path) {
    if ([PreviewWindow]::GetForegroundWindow() -ne $Window) { throw 'Owned preview is not foreground; do not capture other windows' }
    $rect = New-Object PreviewWindow+Rect
    if (-not [PreviewWindow]::GetWindowRect($Window, [ref]$rect) -or $rect.Left -lt 0 -or $rect.Top -lt 0) { throw 'Owned window bounds unavailable/offscreen' }
    $bitmap = New-Object Drawing.Bitmap ($rect.Right - $rect.Left),($rect.Bottom - $rect.Top)
    $graphics = [Drawing.Graphics]::FromImage($bitmap)
    try {
        $graphics.CopyFromScreen($rect.Left, $rect.Top, 0, 0, $bitmap.Size)
        $bitmap.Save($Path, [Drawing.Imaging.ImageFormat]::Png)
    } finally { $graphics.Dispose(); $bitmap.Dispose() }
    return $rect
}
$records = @()
foreach ($scale in @(80,150)) {
    $dir = Join-Path $Output "scale-$scale"
    New-Item -ItemType Directory -Path $dir | Out-Null
    $settings = Join-Path $dir 'settings.json'
    $language = 'zh_CN'; $theme = 'light'
    if ($scale -eq 150) { $language = 'en_US'; $theme = 'dark' }
    $configuration = @{ schema_version=1; ui_scale=$scale; language=$language; theme=$theme; font_size=13; hardware_accel=$true; render_gpu='auto'; boundary_fixture='unknown field must survive' } | ConvertTo-Json
    [IO.File]::WriteAllText($settings, $configuration, (New-Object Text.UTF8Encoding $false))
    $configHash = (Get-FileHash -LiteralPath $settings -Algorithm SHA256).Hash
    $oldOverride = [Environment]::GetEnvironmentVariable('GPUROUTE_CONFIG_DIR', 'Process')
    try {
        # Explicit --preview fixes the store/actions capability to Mock. Override is child-scoped.
        $env:GPUROUTE_CONFIG_DIR = $dir
        $p = Start-Process -FilePath $Exe -ArgumentList @('--preview','--demo','10000','--malformed') -PassThru
    } finally { [Environment]::SetEnvironmentVariable('GPUROUTE_CONFIG_DIR', $oldOverride, 'Process') }
    try {
        $deadline = [Diagnostics.Stopwatch]::StartNew()
        do {
            Start-Sleep -Milliseconds 200
            $p.Refresh()
            if ($p.HasExited) { throw 'Preview exited before window readiness' }
        } while ($p.MainWindowHandle -eq [IntPtr]::Zero -and $deadline.ElapsedMilliseconds -lt 15000)
        if ($p.MainWindowHandle -eq [IntPtr]::Zero -or $p.Path -ne $Exe) { throw 'Owned preview window not ready' }
        $window = $p.MainWindowHandle
        $null = [PreviewWindow]::SetForegroundWindow($window)
        Start-Sleep -Seconds 2
        $rect = Capture $window (Join-Path $dir 'initial.png')
        # Target only this mock window. No global SendKeys, app launch, preference action or click.
        for ($i=0; $i -lt 80; $i++) {
            if (-not [PreviewWindow]::PostMessageW($window,0x100,[IntPtr]0x28,[IntPtr]0) -or
                -not [PreviewWindow]::PostMessageW($window,0x101,[IntPtr]0x28,[IntPtr]0)) { throw 'Owned-window navigation message failed' }
        }
        $x = [int](($rect.Right-$rect.Left)/2); $y = [int](($rect.Bottom-$rect.Top)/2)
        $clientPoint = [IntPtr](($y -shl 16) -bor $x)
        $screenPoint = [IntPtr]((($rect.Top+$y) -shl 16) -bor ($rect.Left+$x))
        if (-not [PreviewWindow]::PostMessageW($window,0x200,[IntPtr]0,$clientPoint) -or
            -not [PreviewWindow]::PostMessageW($window,0x20A,[IntPtr](-2400*65536),$screenPoint)) { throw 'Owned-window scroll message failed' }
        Start-Sleep -Seconds 2
        $null = Capture $window (Join-Path $dir 'navigation-scroll.png')
        $dpi = [PreviewWindow]::GetDpiForWindow($window)
        if (-not $p.CloseMainWindow()) { throw 'Preview close failed' }
        $closing = $p; $p = $null
        Wait-CandidateProcess $closing 10000
        Assert-CandidateHash $settings $configHash
        $records += [PSCustomObject]@{ scale=$scale; language=$language; theme=$theme; actual_window_dpi=$dpi; requested_demo_rows=10000; configuration_unchanged=$true; clean_exit=$true; sha256=$ExpectedHash; scope='Native own-window capture and queued arrow/scroll input in mock mode. Requires visual inspection; queued input is not a verified row-state assertion or input-to-present timing. UI-scale boundaries are NOT a substitute for a different OS DPI/monitor.' }
    } finally {
        if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force; $null = $p.WaitForExit(5000); $p.Dispose() }
    }
}
Assert-CandidateHash $Exe $ExpectedHash
$records | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $Output 'boundaries.json') -Encoding UTF8
Write-Output 'Captured mock-only scale boundaries and navigation/scroll; manual inspection required'
