$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$targets = @(
    @{ Name = "topbar";        Src = Join-Path $repoRoot "target\release\topbar.exe";        Dst = "C:\Program Files\topbar\topbar.exe";               Bak = "C:\Program Files\topbar\topbar.exe.bak-v0.9.0" },
    @{ Name = "rust-settings"; Src = Join-Path $repoRoot "target\release\rust-settings.exe"; Dst = "C:\Program Files\rust-settings\rust-settings.exe"; Bak = "C:\Program Files\rust-settings\rust-settings.exe.bak-v0.9.0" },
    @{ Name = "rust-explorer"; Src = Join-Path $repoRoot "target\release\rust-explorer.exe"; Dst = "C:\Program Files\rust-explorer\rust-explorer.exe"; Bak = "C:\Program Files\rust-explorer\rust-explorer.exe.bak-v0.9.0" }
)

$available = $targets | Where-Object { Test-Path $_.Src }
if (-not $available) {
    Write-Host "ERROR: No se encontraron binarios compilados en $repoRoot\target\release\" -ForegroundColor Red
    Write-Host "Compila primero con: cargo build --release -j 4 -p topbar --bin topbar -p rust-settings --bin rust-settings -p rust-explorer --bin rust-explorer"
    Read-Host "Presiona Enter para salir"
    exit 1
}

$isAdmin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Start-Process -FilePath "powershell.exe" -Verb RunAs -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`""
    exit 0
}

Write-Host "[1/4] Cerrando OpenWith fantasma y procesos de WinRusty..." -ForegroundColor Cyan
Get-Process -Name "OpenWith" -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
foreach ($t in $available) {
    Get-Process -Name $t.Name -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}
Start-Sleep -Milliseconds 800

Write-Host "[2/4] Guardando respaldo v0.9.0 (si no existe)..." -ForegroundColor Cyan
foreach ($t in $available) {
    if ((Test-Path $t.Dst) -and (-not (Test-Path $t.Bak))) {
        Copy-Item -Path $t.Dst -Destination $t.Bak -Force
        Write-Host "  Respaldo: $($t.Bak)"
    }
}

Write-Host "[3/4] Instalando binarios compilados de WinRusty..." -ForegroundColor Cyan
foreach ($t in $available) {
    Copy-Item -Path $t.Src -Destination $t.Dst -Force
    Write-Host "  Instalado: $($t.Dst)"
}

Write-Host "[4/4] Reiniciando escritorio, barra y Settings Fluent..." -ForegroundColor Green
$reDst = "C:\Program Files\rust-explorer\rust-explorer.exe"
$tbDst = "C:\Program Files\topbar\topbar.exe"
$rsDst = "C:\Program Files\rust-settings\rust-settings.exe"

if (Test-Path $reDst) { Start-Process -FilePath $reDst -ArgumentList "--desktop" }
Start-Sleep -Milliseconds 500
if (Test-Path $tbDst) { Start-Process -FilePath $tbDst }
Start-Sleep -Milliseconds 500
if (Test-Path $rsDst) { Start-Process -FilePath $rsDst }

Write-Host ""
Write-Host "Listo! WinRusty actualizado y en ejecucion." -ForegroundColor Green
Start-Sleep -Seconds 2
