# Optional local Authenticode code-signing helper for WinRusty development builds.
#
# Creates or reuses a local self-signed CodeSigningCert in Cert:\CurrentUser\My and signs
# target\release\*.exe with SHA-256 using signtool.exe.
#
# IMPORTANT: Self-signed certificates are strictly for LOCAL DEV AND TESTING ONLY.
# They do NOT provide public trust or suppress SmartScreen for other users.
# Never export or commit .pfx, .key, or .pem files to Git.
#
# Usage:
#   powershell -ExecutionPolicy Bypass -File scripts\sign-dev.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\sign-dev.ps1 -Path target\release\WinRusty.exe
#   powershell -ExecutionPolicy Bypass -File scripts\sign-dev.ps1 -Subject "CN=WinRusty Dev"

param(
    [string]$Subject = 'CN=WinRusty Local Dev',
    [string[]]$Path
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot

Write-Host 'NOTE: Self-signed certificates are for LOCAL DEV/TESTING only.' -ForegroundColor Yellow
Write-Host '      Do NOT distribute self-signed binaries as publicly trusted releases.' -ForegroundColor Yellow
Write-Host '      NEVER commit .pfx, .key, or .pem private key files to the repository.' -ForegroundColor Yellow
Write-Host ''

# Locate signtool.exe (PATH first, then Windows SDK kits).
$signtool = (Get-Command signtool.exe -ErrorAction SilentlyContinue).Source
if (-not $signtool) {
    $kits = @(
        "${env:ProgramFiles(x86)}\Windows Kits\10\bin",
        "${env:ProgramFiles}\Windows Kits\10\bin"
    )
    foreach ($kit in $kits) {
        if (Test-Path $kit) {
            $found = Get-ChildItem -Path $kit -Filter 'signtool.exe' -Recurse -ErrorAction SilentlyContinue |
                Where-Object { $_.FullName -match '\\x64\\signtool\.exe$' } |
                Sort-Object FullName -Descending |
                Select-Object -First 1
            if ($found) { $signtool = $found.FullName; break }
        }
    }
}
if (-not $signtool) {
    throw 'signtool.exe not found. Install the Windows 10/11 SDK (Signing Tools for Desktop Apps) or add signtool.exe to PATH.'
}

# Resolve target executables.
if (-not $Path -or $Path.Count -eq 0) {
    $releaseDir = Join-Path $root 'target\release'
    if (-not (Test-Path $releaseDir)) {
        throw "Release directory not found: $releaseDir. Run scripts\build-all.ps1 first."
    }
    $targets = @(Get-ChildItem -Path $releaseDir -Filter '*.exe' -File | ForEach-Object FullName)
} else {
    $targets = @($Path | ForEach-Object { (Resolve-Path $_).Path })
}
if ($targets.Count -eq 0) {
    throw 'No .exe files found to sign.'
}

# Reuse existing valid self-signed code-signing cert in CurrentUser\My or create a new one.
$now = Get-Date
$cert = Get-ChildItem -Path 'Cert:\CurrentUser\My' -CodeSigningCert |
    Where-Object { $_.Subject -eq $Subject -and $_.NotAfter -gt $now.AddDays(7) -and $_.HasPrivateKey } |
    Sort-Object NotAfter -Descending |
    Select-Object -First 1

if (-not $cert) {
    Write-Host "Creating self-signed code-signing certificate: $Subject" -ForegroundColor Cyan
    $cert = New-SelfSignedCertificate `
        -Type CodeSigningCert `
        -Subject $Subject `
        -CertStoreLocation 'Cert:\CurrentUser\My' `
        -HashAlgorithm 'SHA256' `
        -KeyAlgorithm 'RSA' `
        -KeyLength 2048 `
        -NotAfter $now.AddYears(1)
} else {
    Write-Host "Reusing existing certificate: $($cert.Thumbprint) ($($cert.Subject))" -ForegroundColor Cyan
}

foreach ($exe in $targets) {
    Write-Host "Signing $exe ..."
    & $signtool sign /fd SHA256 /sha1 $cert.Thumbprint /s My $exe
    if ($LASTEXITCODE -ne 0) {
        throw "signtool failed for $exe (exit code $LASTEXITCODE)"
    }
}

Write-Host ''
Write-Host "Signed $($targets.Count) executable(s) with thumbprint $($cert.Thumbprint)." -ForegroundColor Green
Write-Host 'To verify locally: Get-AuthenticodeSignature <path-to-exe>'
