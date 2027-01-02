param([switch]$PreviewOnly)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$source = Join-Path $root 'UsageWidget.cs'
$exe = Join-Path $root 'ChatGPTUsageWidget.exe'
$csc = Join-Path $env:SystemRoot 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
if (-not (Test-Path -LiteralPath $csc -PathType Leaf)) { throw 'Windows .NET Framework compiler not found.' }
& $csc /nologo /target:winexe /optimize+ /r:System.Windows.Forms.dll /r:System.Drawing.dll /out:$exe $source
if ($LASTEXITCODE -ne 0) { throw 'Widget build failed.' }
if ($PreviewOnly) {
    $preview = Join-Path $root 'widget-preview.png'
    $p = Start-Process -FilePath $exe -ArgumentList @('--preview', ('"' + $preview + '"')) -WindowStyle Hidden -PassThru -Wait
    if ($p.ExitCode -ne 0 -or -not (Test-Path -LiteralPath $preview)) { throw 'Preview failed.' }
    Write-Output "Synthetic preview: $preview"
    return
}
$python = (Get-Command python.exe -ErrorAction Stop).Source
$bridge = Join-Path $root 'bridge.py'
& $python $bridge
if ($LASTEXITCODE -ne 0) { Write-Warning 'Usage unavailable. Sign in to the official Codex app; the widget will retry.' }
$widget = Start-Process -FilePath $exe -WindowStyle Normal -PassThru
try {
    while (-not $widget.WaitForExit(120000)) {
        & $python $bridge
        if ($LASTEXITCODE -ne 0) { Write-Warning 'Usage refresh unavailable.' }
    }
} finally {
    if (-not $widget.HasExited) { Stop-Process -Id $widget.Id -ErrorAction SilentlyContinue }
}
