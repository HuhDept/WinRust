# Exercise the installer's real shortcut routine in an isolated directory.
$ErrorActionPreference = 'Stop'
$dir = Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid().ToString())
[void][IO.Directory]::CreateDirectory($dir)
$script = Join-Path $PSScriptRoot '..\src\install\wintools-link.ps1'
$exe = Join-Path $dir 'wintools.exe'
$en = Join-Path $dir 'WinRust Notepad.lnk'
$tw = Join-Path $dir 'WinRust 記事本.lnk'
$sh = New-Object -ComObject WScript.Shell
function Test-LinkChange([bool]$Remove) {
    & $script $exe notepad 0 $tw @($en, $tw) $Remove
}
function New-TestLink($Path, $Target, $Argument) {
    $link = $sh.CreateShortcut($Path)
    $link.TargetPath = $Target
    $link.Arguments = $Argument
    $link.Save()
}
try {
    New-TestLink $en $exe notepad
    $hash = (Get-FileHash $en).Hash
    Test-LinkChange $false
    if ((Get-FileHash $en).Hash -ne $hash -or (Test-Path $tw)) { throw 'update changed a pin' }
    Test-LinkChange $true
    if (Test-Path $en) { throw 'owned shortcut left behind' }
    Test-LinkChange $false
    if ($sh.CreateShortcut($tw).Arguments -ne 'notepad') { throw 'missing translated shortcut' }
    Test-LinkChange $true
    New-TestLink $tw $exe calc
    New-TestLink $en (Join-Path $dir 'custom.exe') notepad
    $hashes = (Get-FileHash $en,$tw).Hash -join ','
    $conflict = $false
    try { Test-LinkChange $false } catch { $conflict = $true }
    if (!$conflict) { throw 'missing conflict warning' }
    Test-LinkChange $true
    if (((Get-FileHash $en,$tw).Hash -join ',') -ne $hashes) { throw 'foreign shortcut changed' }
    Test-LinkChange $true
    'Shortcut checks passed'
} finally {
    foreach ($path in $en,$tw) { [IO.File]::Delete($path) }
    [IO.Directory]::Delete($dir)
}
