# Captures a rectangle of the screen into a PNG, independent of any window (for the bar, its flyouts, the desktop).
# Unlike shot-window.ps1 it needs no process or window handle: it copies what is on screen right now.
# Run it from PowerShell 7+ (pwsh). Needs an interactive desktop; never touches settings or processes.
#
#   shot-region.ps1 out.png                              whole primary screen
#   shot-region.ps1 out.png -Monitor 0                   all monitors (virtual screen)
#   shot-region.ps1 out.png -Monitor 2                   another monitor (1 = primary, then the rest)
#   shot-region.ps1 out.png -Edge top -Height 64         strip along the top edge (bar acceptance)
#   shot-region.ps1 out.png -Edge bottom -Height 64 -Monitor 0
#   shot-region.ps1 out.png -X 100 -Y 20 -Width 640 -Height 200   explicit region (physical pixels)
#   shot-region.ps1 out.png -Edge top -Height 80 -DelayMs 500     wait before grabbing (animations/flyouts)
param(
    [Parameter(Mandatory, Position = 0)][string]$Png,
    [int]$X = 0,
    [int]$Y = 0,
    [int]$Width = 0,
    [int]$Height = 0,
    [ValidateSet('top', 'bottom', 'left', 'right')][string]$Edge,
    [int]$Monitor = 1,
    [int]$DelayMs = 0
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class ShotRegionDpi {
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr value);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
'@
# Per-monitor DPI awareness V2, like topbar: Screen bounds and CopyFromScreen are then in physical pixels.
if (-not [ShotRegionDpi]::SetProcessDpiAwarenessContext([IntPtr]::new(-4))) { [void][ShotRegionDpi]::SetProcessDPIAware() }

$screens = @([System.Windows.Forms.Screen]::AllScreens)
function Get-BaseRegion {
    if ($Monitor -eq 0) {
        $v = [System.Windows.Forms.SystemInformation]::VirtualScreen
        return @{ Left = $v.Left; Top = $v.Top; Width = $v.Width; Height = $v.Height }
    }
    # 1 = primary, then the other screens in their reported order.
    $ordered = @($screens | Where-Object Primary) + @($screens | Where-Object { -not $_.Primary })
    if ($Monitor -lt 1 -or $Monitor -gt $ordered.Count) {
        throw "Monitor $Monitor is out of range (1..$($ordered.Count); 0 = all monitors)"
    }
    $b = $ordered[$Monitor - 1].Bounds
    return @{ Left = $b.Left; Top = $b.Top; Width = $b.Width; Height = $b.Height }
}

$base = Get-BaseRegion
if ($Edge) {
    # A strip along one edge of the base region; Width/Height override its thickness when given.
    switch ($Edge) {
        'top'    { $w = if ($Width  -gt 0) { $Width  } else { $base.Width  }; $h = if ($Height -gt 0) { $Height } else { 80 }; $rx = $base.Left; $ry = $base.Top }
        'bottom' { $w = if ($Width  -gt 0) { $Width  } else { $base.Width  }; $h = if ($Height -gt 0) { $Height } else { 80 }; $rx = $base.Left; $ry = $base.Top + $base.Height - $h }
        'left'   { $w = if ($Width  -gt 0) { $Width  } else { 80 }; $h = if ($Height -gt 0) { $Height } else { $base.Height }; $rx = $base.Left; $ry = $base.Top }
        'right'  { $w = if ($Width  -gt 0) { $Width  } else { 80 }; $h = if ($Height -gt 0) { $Height } else { $base.Height }; $rx = $base.Left + $base.Width - $w; $ry = $base.Top }
    }
} elseif ($Width -gt 0 -or $Height -gt 0) {
    if ($Width -le 0 -or $Height -le 0) { throw 'An explicit region needs both -Width and -Height' }
    $rx = $X; $ry = $Y; $w = $Width; $h = $Height
} else {
    $rx = $base.Left; $ry = $base.Top; $w = $base.Width; $h = $base.Height
}

# Clamp to the virtual desktop so an edge strip never asks CopyFromScreen for pixels outside it.
$v = [System.Windows.Forms.SystemInformation]::VirtualScreen
$left = [Math]::Max($rx, $v.Left)
$top = [Math]::Max($ry, $v.Top)
$right = [Math]::Min($rx + $w, $v.Right)
$bottom = [Math]::Min($ry + $h, $v.Bottom)
if ($right -le $left -or $bottom -le $top) { throw "Region ${rx},${ry} ${w}x${h} lies outside the desktop" }
$w = $right - $left; $h = $bottom - $top

if ($DelayMs -gt 0) { Start-Sleep -Milliseconds $DelayMs }
$out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Png)
$dir = Split-Path -Parent $out
if ($dir -and -not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Force -Path $dir | Out-Null }

$bmp = New-Object System.Drawing.Bitmap $w, $h, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
try {
    $g.CopyFromScreen($left, $top, 0, 0, (New-Object System.Drawing.Size $w, $h), [System.Drawing.CopyPixelOperation]::SourceCopy)
    $bmp.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
} finally {
    $g.Dispose()
    $bmp.Dispose()
}
"saved $Png ($w x $h at $left,$top)"
