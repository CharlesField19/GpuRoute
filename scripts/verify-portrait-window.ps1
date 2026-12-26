param(
    [Parameter(Mandatory)][string]$Exe,
    [Parameter(Mandatory)][string]$ExpectedHash,
    [Parameter(Mandatory)][string]$Output
)
. "$PSScriptRoot\candidate-common.ps1"
$Exe=(Resolve-Path -LiteralPath $Exe).Path
Assert-CandidateHash $Exe $ExpectedHash
if(Test-Path -LiteralPath $Output){throw 'Native portrait evidence already exists'}
New-Item -ItemType Directory -Path $Output | Out-Null
$Output=(Resolve-Path -LiteralPath $Output).Path
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class PortraitNative {
 [StructLayout(LayoutKind.Sequential)] public struct Rect {public int Left,Top,Right,Bottom;}
 [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hwnd,out Rect rect);
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd,IntPtr after,int x,int y,int width,int height,uint flags);
 [DllImport("gdi32.dll")] public static extern IntPtr CreateRectRgn(int left,int top,int right,int bottom);
 [DllImport("user32.dll")] public static extern int GetWindowRgn(IntPtr hwnd,IntPtr region);
 [DllImport("gdi32.dll")] public static extern bool PtInRegion(IntPtr region,int x,int y);
 [DllImport("gdi32.dll")] public static extern bool DeleteObject(IntPtr handle);
}
'@
function Window-Geometry([IntPtr]$Window) {
 $rect=New-Object PortraitNative+Rect
 if(-not [PortraitNative]::GetWindowRect($Window,[ref]$rect)){throw 'Owned window geometry unavailable'}
 $width=$rect.Right-$rect.Left; $height=$rect.Bottom-$rect.Top
 $region=[PortraitNative]::CreateRectRgn(0,0,0,0)
 if($region -eq [IntPtr]::Zero){throw 'Unable to allocate inspection region'}
 try {
  $kind=[PortraitNative]::GetWindowRgn($Window,$region)
  if($kind -eq 0){throw 'No explicit native rounded region'}
  $corner=[PortraitNative]::PtInRegion($region,0,0)
  $center=[PortraitNative]::PtInRegion($region,[int]($width/2),[int]($height/2))
  if($corner -or -not $center){throw 'Native region is not a rounded visible window'}
  [PSCustomObject]@{width=$width;height=$height;region_kind=$kind;corner_excluded=(-not $corner);center_included=$center}
 } finally {$null=[PortraitNative]::DeleteObject($region)}
}
$p=Start-Process -FilePath $Exe -ArgumentList @('--smoke-output',"`"$Output\mock`"",'--demo','5000','--malformed','--hold-ms','120000') -PassThru
try {
 $clock=[Diagnostics.Stopwatch]::StartNew()
 do {
  Start-Sleep -Milliseconds 150
  $p.Refresh()
  if($p.HasExited){throw 'Owned preview exited before readiness'}
 } while(($p.MainWindowHandle -eq [IntPtr]::Zero -or -not (Test-Path -LiteralPath "$Output\mock\smoke.json")) -and $clock.ElapsedMilliseconds -lt 30000)
 if($p.MainWindowHandle -eq [IntPtr]::Zero -or $p.Path -ne $Exe){throw 'Owned preview identity/window unavailable'}
 if(-not (Test-Path -LiteralPath "$Output\mock\smoke.json")){throw 'Owned preview did not finish its first screenshot/metrics frame'}
 $window=$p.MainWindowHandle
 Start-Sleep -Seconds 2
 $initial=Window-Geometry $window
 if([Math]::Abs($initial.width/$initial.height-9.0/16.0)-gt 0.02){throw 'Default window is not portrait 9:16'}
 $records=@($initial)
 foreach($size in @(@(420,740),@(760,680),@(504,896))) {
  # Size only our mock window, without moving, activating or changing Z-order.
  if(-not [PortraitNative]::SetWindowPos($window,[IntPtr]::Zero,0,0,$size[0],$size[1],0x16)){throw 'Owned-window resize request failed'}
  Start-Sleep -Milliseconds 700
  $state=Window-Geometry $window
  if([Math]::Abs($state.width-$size[0])-gt 2 -or [Math]::Abs($state.height-$size[1])-gt 2){throw 'Owned window refused independent width/height changes'}
  $records+=$state
 }
 $null=Read-CandidateSmoke "$Output\mock" 5000 hardware 1.1.1
 if(-not $p.CloseMainWindow()){throw 'Owned preview close failed'}
 $closing=$p; $p=$null
 Wait-CandidateProcess $closing 10000
 Assert-CandidateHash $Exe $ExpectedHash
 [PSCustomObject]@{sha256=$ExpectedHash;states=$records;clean_exit=$true;scope='Mock-only native 9:16 initial geometry, independent SetWindowPos resizing and real window-region corner checks. No foreground activation, global input, registry/config writes or real app actions. Does not replace manual edge-drag, snapping, maximize or OS-DPI acceptance.'}|ConvertTo-Json -Depth 6|Set-Content -LiteralPath "$Output\native-window.json" -Encoding UTF8
 Write-Output 'PASS native mock window resize and rounded region checks'
} finally {
 if($p -and -not $p.HasExited){Stop-Process -Id $p.Id -Force;$null=$p.WaitForExit(5000);$p.Dispose()}
}
