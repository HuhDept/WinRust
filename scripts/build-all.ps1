# Full build: every plugin into payload\, then the launcher with all of them embedded (one self-contained exe).
#   powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1 [-Target aarch64-pc-windows-msvc]
# Close a running plugin-launcher.exe first.
param([string]$Target)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if ($Target) { . "$PSScriptRoot\build-plugins.ps1" -Target $Target } else { . "$PSScriptRoot\build-plugins.ps1" }
$exeRel = if ($Target) { "target\$Target\release\plugin-launcher.exe" } else { 'target\release\plugin-launcher.exe' }
$exe = Join-Path $root $exeRel
if ((Build $root '-p', 'plugin-launcher') -notcontains $exe -or -not (Test-Path -LiteralPath $exe -PathType Leaf)) {
    throw "Expected launcher build output not found: $exe"
}
Write-Host "done: $exe"
