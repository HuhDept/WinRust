# Starts a built program, saves a PNG of its window and closes the process it started. For looking at a UI change.
# Only for programs with an ordinary window (rust-settings, rust-explorer, wintools, photoview, wiztree).
# Never topbar or the installer: they change the desktop or need admin rights.
#   shot-window.ps1 rust-settings out.png [arguments...]
param([Parameter(Mandatory)][ValidateSet('rust-settings', 'rust-explorer', 'wintools', 'photoview', 'wiztree')][string]$Name,
    [Parameter(Mandatory)][string]$Png, [Parameter(ValueFromRemainingArguments)][string[]]$Rest)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)
cargo build -q -p $Name; if ($LASTEXITCODE) { exit 1 }
Add-Type -AssemblyName System.Drawing
Add-Type 'using System; using System.Runtime.InteropServices; public static class Shot {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware(); }'
[void][Shot]::SetProcessDPIAware()
# With Settings already open, a plain start only brings that window forward and exits; a page opens a window of its own.
if ($Name -eq 'rust-settings' -and -not $Rest -and (Get-Process rust-settings -ErrorAction SilentlyContinue)) { $Rest = 'ms-settings:display' }
$start = @{ FilePath = "target\debug\$Name.exe"; PassThru = $true }
if ($Rest) { $start.ArgumentList = $Rest }
$p = Start-Process @start
try {
    $r = New-Object Shot+RECT
    for ($i = 0; $i -lt 50; $i++) {
        Start-Sleep -Milliseconds 100; $p.Refresh()
        # rust-explorer hands over to a copy of itself and ends at once: the window, and the process to close, are the copy's
        if ($p.HasExited) {
            $child = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($p.Id) AND Name='$Name.exe'" | Select-Object -First 1
            if ($child) { $p = Get-Process -Id $child.ProcessId }
            continue
        }
        # a window without a size is not the program's yet
        if ($p.MainWindowHandle -and [Shot]::GetWindowRect($p.MainWindowHandle, [ref]$r) -and $r.R -gt $r.L) { break }
    }
    if ($p.HasExited -or -not $p.MainWindowHandle) { throw "$Name showed no window (already running, or it exited)" }
    Start-Sleep -Milliseconds 800 # first paint and the data behind it
    [void][Shot]::GetWindowRect($p.MainWindowHandle, [ref]$r)
    $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $dc = $g.GetHdc()
    [void][Shot]::PrintWindow($p.MainWindowHandle, $dc, 2) # PW_RENDERFULLCONTENT
    $g.ReleaseHdc($dc)
    $bmp.Save($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Png))
    "saved $Png"
} finally { if (-not $p.HasExited) { Stop-Process -Id $p.Id } }
