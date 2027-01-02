# Publishes a GitHub release with fresh WinRust.exe (x64) and WinRust-arm64.exe (ARM64) installers.
#   release.ps1 v0.2.0 [-Notes "text"] [-Rollout 100] [-Revoke @('v0.1.9')]
# Rebuilds both architectures (build-all.ps1), pushes pending changes, tags, uploads both exes.
# For the auto-updater (src/update) it also uploads manifest.txt/manifest.sig and manifest-arm64.txt/manifest-arm64.sig,
# plus an optional signed policy.txt/policy.sig when -Rollout < 100 or -Revoke is passed (keeping manifest.txt 100%
# compatible with pre-policy clients). All files are signed with %USERPROFILE%\.winrust\update-signing.key (tools/winrust-sign).
# Finally, when -Rollout is 100 (and the release is not self-revoked), it points bucket/winrust.json (Scoop) at the release.
param([Parameter(Mandatory)][string]$Version, [string]$Notes, [ValidateRange(0, 100)][int]$Rollout = 100, [string[]]$Revoke = @())
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Set-Location $root
if ($Version -notmatch '^v\d+\.\d+\.\d+$') { throw 'version must look like v0.2.0' }
foreach ($rv in $Revoke) {
    if ($rv -notmatch '^v\d+\.\d+\.\d+$') { throw "revoked version '$rv' must look like v0.2.0" }
}
if ($env:PROCESSOR_ARCHITECTURE -ne 'AMD64') {
    throw 'release.ps1 must run on an x64 Windows host (it builds x64 natively and cross-compiles ARM64)'
}
$arm64Target = 'aarch64-pc-windows-msvc'
$installedTargets = @(rustup target list --installed)
if ($LASTEXITCODE -or $installedTargets -notcontains $arm64Target) {
    throw "ARM64 target missing: run 'rustup target add $arm64Target' and install Visual Studio ARM64 C++ build tools"
}
# the installer shows its own version (CARGO_PKG_VERSION) and compares it with the latest release
$toml = Get-Content "$root\Cargo.toml" -Raw
$toml = [regex]::Replace($toml, '(?m)^version = "[^"]*"', "version = `"$($Version.TrimStart('v'))`"", 1)
[IO.File]::WriteAllText("$root\Cargo.toml", $toml)
cargo update --workspace --offline; if ($LASTEXITCODE) { throw 'Cargo.lock update failed' } # the build is --locked
# Build ARM64 first, then x64 so payload\ ends up matching the native x64 host build.
& "$PSScriptRoot\build-all.ps1" -Target $arm64Target
& "$PSScriptRoot\build-all.ps1"
cargo build --release -p winrust-sign; if ($LASTEXITCODE) { throw 'winrust-sign build failed' }
# signed before anything is pushed or tagged: a missing key must not leave a half-made release
$dir = Join-Path $env:TEMP "winrust-release-$Version"
if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
New-Item -ItemType Directory $dir | Out-Null
$exe = Join-Path $dir 'WinRust.exe'
$exeArm64 = Join-Path $dir 'WinRust-arm64.exe'
Copy-Item "$root\target\release\plugin-launcher.exe" $exe -Force
Copy-Item "$root\target\$arm64Target\release\plugin-launcher.exe" $exeArm64 -Force
$sha = { param($p) (Get-FileHash $p -Algorithm SHA256).Hash.ToLower() }
$x64Hash = & $sha $exe
$arm64Hash = & $sha $exeArm64
# manifest names are the payload.txt names; the asset gets dots for spaces (GitHub would rename it that way anyway)
# only each arch's installer exe is attached (the plugins ride inside it); each manifest lists its own exe alone
$utf8NoBom = New-Object Text.UTF8Encoding $false
$assets = @($exe, $exeArm64)
foreach ($entry in @(
    @{ Manifest = 'manifest.txt'; Sig = 'manifest.sig'; Asset = 'WinRust.exe'; Hash = $x64Hash },
    @{ Manifest = 'manifest-arm64.txt'; Sig = 'manifest-arm64.sig'; Asset = 'WinRust-arm64.exe'; Hash = $arm64Hash }
)) {
    $manifest = Join-Path $dir $entry.Manifest
    $sig = Join-Path $dir $entry.Sig
    [IO.File]::WriteAllText($manifest, "winrust-manifest 1`nversion $Version`n$($entry.Hash) $($entry.Asset)`n", $utf8NoBom)
    & "$root\target\release\winrust-sign.exe" sign $manifest $sig
    if ($LASTEXITCODE) { throw 'signing failed: is the key in %USERPROFILE%\.winrust\update-signing.key?' }
    $assets += @($manifest, $sig)
}
if ($Rollout -lt 100 -or $Revoke.Count -gt 0) {
    $plines = [System.Collections.Generic.List[string]]::new()
    $plines.Add('winrust-policy 1')
    $plines.Add("version $Version")
    if ($Rollout -lt 100) { $plines.Add("rollout $Rollout") }
    foreach ($rv in $Revoke) { $plines.Add("revoke $rv") }
    $policy = Join-Path $dir 'policy.txt'
    $policySig = Join-Path $dir 'policy.sig'
    [IO.File]::WriteAllText($policy, ($plines -join "`n") + "`n", $utf8NoBom)
    & "$root\target\release\winrust-sign.exe" sign $policy $policySig
    if ($LASTEXITCODE) { throw 'policy signing failed: is the key in %USERPROFILE%\.winrust\update-signing.key?' }
    $assets += @($policy, $policySig)
}
& "$PSScriptRoot\publish.ps1" -Message "Release $Version"
# publish.ps1 fails without stopping this script (main moved while we built): never tag a commit main does not have
$remote = "$(git ls-remote origin refs/heads/main)".Split("`t")[0]
if ($remote -ne (git rev-parse HEAD)) { throw "main on GitHub is not this commit: merge origin/main and run the release again" }
git tag $Version
git push origin $Version
if ($Notes) {
    # through a file: Windows PowerShell mangles double quotes inside a multi-line argument to a native exe
    $nf = Join-Path $env:TEMP "winrust-notes-$Version.md"
    [IO.File]::WriteAllText($nf, $Notes, $utf8NoBom)
    gh release create $Version @assets --repo HuhDept/WinRust --title "WinRust $Version" --notes-file $nf
    Remove-Item $nf
}
else { gh release create $Version @assets --repo HuhDept/WinRust --title "WinRust $Version" --generate-notes }
if ($LASTEXITCODE) { throw "gh release create failed (the tag $Version is already pushed: rerun only this step)" }
# Scoop bucket (bucket/winrust.json): only promote full unrevoked 100% rollouts to Scoop.
if ($Rollout -eq 100 -and ($Revoke -notcontains $Version)) {
    $bucket = "$root\bucket\winrust.json"
    $scoop = [IO.File]::ReadAllText($bucket) | ConvertFrom-Json
    $scoop.version = $Version.TrimStart('v')
    $scoop.architecture.'64bit'.url = "https://github.com/HuhDept/WinRust/releases/download/$Version/WinRust.exe"
    $scoop.architecture.'64bit'.hash = $x64Hash
    $arm64Entry = [ordered]@{
        url  = "https://github.com/HuhDept/WinRust/releases/download/$Version/WinRust-arm64.exe#/WinRust.exe"
        hash = $arm64Hash
    }
    $scoop.architecture | Add-Member -Force -NotePropertyName 'arm64' -NotePropertyValue $arm64Entry
    [IO.File]::WriteAllText($bucket, (($scoop | ConvertTo-Json -Depth 4) -replace "`r`n", "`n") + "`n", $utf8NoBom)
    & "$PSScriptRoot\publish.ps1" -Message "Scoop: $Version"
} else {
    Write-Host "Skipping Scoop bucket update for partial/halted/self-revoked release (Rollout=$Rollout)."
}
