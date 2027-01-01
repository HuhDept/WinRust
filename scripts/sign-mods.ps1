# Moderator: marks store mods as checked after review and signs the catalog.
# Usage: scripts\sign-mods.ps1 [file.txt|file.rhai]...   (no files: re-sign the catalog only)
# Writes each file's SHA-256 into mods\verified.txt and signs that list (mods\verified.sig), then signs mods\index.txt
# (mods\index.sig) with the owner's key (%USERPROFILE%\.winrust\update-signing.key, tools/winrust-sign). WinRust shows
# "Checked by a moderator" only for a mod whose downloaded bytes match the signed hash, and only trusts a catalog whose
# index.txt matches the signed index. A file changed later loses the mark until it is checked and signed again.
param([string[]]$Files)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$mods = Join-Path $root 'mods'
$list = Join-Path $mods 'verified.txt'
$indexPath = Join-Path $mods 'index.txt'
$indexBytes = [IO.File]::ReadAllBytes($indexPath)
if ([Text.Encoding]::UTF8.GetString($indexBytes).Contains("`r")) { throw 'index.txt has CRLF line ends: GitHub serves it with LF, the signature would not match' }
$indexText = [Text.Encoding]::UTF8.GetString($indexBytes)
if (($indexText -split "`n")[0].Trim() -ne '# winrust-index 1') { throw 'index.txt must start with # winrust-index 1' }
cargo build --release -p winrust-sign --manifest-path (Join-Path $root 'Cargo.toml'); if ($LASTEXITCODE) { throw 'winrust-sign build failed' }
$sign = Join-Path $root 'target\release\winrust-sign.exe'
$map = @{}
if (Test-Path $list) {
    Get-Content $list -Encoding UTF8 | Select-Object -Skip 1 | ForEach-Object { $h, $f = $_ -split ' ', 2; if ($f) { $map[$f] = $h } }
}
$index = Get-Content $indexPath -Encoding UTF8
foreach ($f in $Files) {
    $f = Split-Path $f -Leaf
    $p = Join-Path $mods $f
    if (-not (Test-Path $p)) { throw "$f is not in mods\" }
    if (-not ($index | Where-Object { ($_ -split '\|')[0].Trim() -eq $f })) { throw "$f is not listed in mods\index.txt" }
    if ([IO.File]::ReadAllText($p).Contains("`r")) { throw "$f has CRLF line ends: GitHub serves it with LF, the hash would not match" }
    $map[$f] = (Get-FileHash $p -Algorithm SHA256).Hash.ToLower()
    "checked: $f"
}
$lines = $map.Keys | Where-Object { Test-Path (Join-Path $mods $_) } | Sort-Object | ForEach-Object { "$($map[$_]) $_" }
[IO.File]::WriteAllText($list, "winrust-mods 1`n" + (($lines -join "`n") + "`n"), (New-Object Text.UTF8Encoding $false))
& $sign sign $list (Join-Path $mods 'verified.sig')
if ($LASTEXITCODE) { throw 'signing failed (no key?)' }
& $sign sign $indexPath (Join-Path $mods 'index.sig')
if ($LASTEXITCODE) { throw 'signing the index failed (no key?)' }
"signed: mods\verified.txt, mods\verified.sig, mods\index.txt, mods\index.sig. Commit them together with the mod."
