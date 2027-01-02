# Builds BetterSnip.exe with the C# compiler that ships with Windows. Nothing to install.
$csc = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
& $csc /nologo /target:winexe /optimize+ /warnaserror+ "/out:$PSScriptRoot\BetterSnip.exe" `
    "/win32icon:$PSScriptRoot\icon.ico" "/win32manifest:$PSScriptRoot\app.manifest" `
    /r:System.dll /r:System.Core.dll /r:System.Drawing.dll /r:System.Windows.Forms.dll "$PSScriptRoot\BetterSnip.cs"
if ($LASTEXITCODE -ne 0) { throw "Build failed (is BetterSnip still running? Quit it from the tray first.)" }
Write-Host "Built $PSScriptRoot\BetterSnip.exe"
