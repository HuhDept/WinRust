# Builds every plugin and copies the exes listed in payload.txt into payload\. No admin needed.
#   powershell -ExecutionPolicy Bypass -File scripts\build-plugins.ps1 [-Target aarch64-pc-windows-msvc]
# cargo only rebuilds what changed, so this is also the fast path after editing one plugin.
param([string]$Target)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
# Packaging and local updates expect native target/release paths, not redirected targets.
if ($env:CARGO_TARGET_DIR -or $env:CARGO_BUILD_TARGET_DIR -or $env:CARGO_BUILD_TARGET) {
    throw 'Unset Cargo target directory/target overrides before packaging'
}
function Build([string]$dir, [string[]]$a) {
    Push-Location $dir
    try {
        $tArgs = if ($Target) { @('--target', $Target) } else { @() }
        cargo build --release --locked --message-format=json-render-diagnostics @tArgs @a | ForEach-Object {
            $message = $_ | ConvertFrom-Json
            if ($message.reason -eq 'compiler-artifact' -and $message.executable) {
                [IO.Path]::GetFullPath($message.executable)
            }
        }
        if ($LASTEXITCODE) { throw "cargo build failed in $dir" }
    } finally { Pop-Location }
}
$built = @(Build $root '--workspace', '--exclude', 'plugin-launcher', '--features', 'winrust-common/ed25519-dalek' # plugins before the launcher; unify ed25519-dalek so plugin-launcher reuses winrust-common
    Build "$root\plugins\rust-search" @()) # separate workspace (panic = unwind)
# Validate every expected executable against this build before changing the payload.
$payload = foreach ($l in Get-Content "$root\payload.txt") {
    if ($l -match '^\s*(#|$)') { continue }
    $name, $src = $l -split '=', 2
    $rel = $src.Trim()
    if ($Target) { $rel = $rel.Replace('target/release/', "target/$Target/release/") }
    $source = [IO.Path]::GetFullPath((Join-Path $root $rel))
    if ($built -notcontains $source -or -not (Test-Path -LiteralPath $source -PathType Leaf)) {
        throw "Expected build output not found: $source"
    }
    @{ name = $name.Trim(); source = $source }
}
New-Item -ItemType Directory -Force "$root\payload" | Out-Null
foreach ($file in $payload) {
    Copy-Item -LiteralPath $file.source -Destination (Join-Path "$root\payload" $file.name) -Force
}
Write-Host "payload\ refreshed"
