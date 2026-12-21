param($Exe, $Tool, $Icon, $Preferred, [string[]]$Names, [bool]$Remove)
$ErrorActionPreference = 'Stop'
$sh = New-Object -ComObject WScript.Shell
foreach ($path in ($Names | Select-Object -Unique)) {
    if (!(Test-Path -LiteralPath $path)) { continue }
    if ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
    $link = $sh.CreateShortcut($path)
    if ($link.TargetPath -ne $Exe -or $link.Arguments -cne $Tool) { continue }
    # Existing pins refer to the full path. Keep the file and any custom icon.
    if (!$Remove) { return }
    [IO.File]::Delete($path)
}
if ($Remove) { return }
# Never save over an unrelated shortcut, even if it appeared after the check.
$tmp = Join-Path ([IO.Path]::GetDirectoryName($Preferred)) ([guid]::NewGuid().ToString() + '.lnk')
try {
    $link = $sh.CreateShortcut($tmp)
    $link.TargetPath = $Exe
    $link.Arguments = $Tool
    $link.IconLocation = "$Exe,$Icon"
    $link.Save()
    [IO.File]::Move($tmp, $Preferred)
} finally {
    [IO.File]::Delete($tmp)
}
