# The phase-7 RAM gate: total PrivateMemorySize64 of the resident WinRust processes must stay
# under 22 MB after a 60 s warmup and 5 open/close cycles of the search card.
#   powershell -ExecutionPolicy Bypass -File scripts\ram-gate.ps1 [-Seconds 60]
param([int]$Seconds = 60)
$ErrorActionPreference = "Stop"
$names = @("reshell", "winrust-shell", "topbar", "rs-launcher", "rs", "rs-shell", "rust-explorer")
Write-Host "waiting $Seconds s for the desktop to settle..."
Start-Sleep -Seconds $Seconds
for ($i = 0; $i -lt 5; $i++) {
    $p = Start-Process -FilePath "$env:ProgramFiles\WinRust\rs-launcher.exe" -PassThru -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 3
    if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
    Start-Sleep -Seconds 2
}
$procs = Get-CimInstance Win32_Process | Where-Object { $names -contains ($_.Name -replace [regex]::Escape(".exe"), "") }
$total = ($procs | Measure-Object -Property PrivateMemorySize64 -Sum).Sum
$procs | ForEach-Object { "${0,8:N0} KB  {1}" -f ($_.PrivateMemorySize64 / 1KB), $_.Name } | Write-Host
$mb = if ($total) { [math]::Round($total / 1MB, 2) } else { 0 }
Write-Host ("total private bytes: {0:N2} MB (gate: 22 MB)" -f $mb)
if ($mb -gt 22) { throw "RAM gate failed: $mb MB > 22 MB" }
Write-Host "RAM gate passed"
