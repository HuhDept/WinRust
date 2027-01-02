# Builds BetterNotepad.exe with the Visual Studio C++ tools (the free Build Tools are enough).
$ErrorActionPreference = 'Stop'
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = if (Test-Path $vswhere) { & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath }
if (-not $vs) { throw 'C++ tools not found. Install them with: winget install Microsoft.VisualStudio.2022.BuildTools --override "--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"' }

$obj = Join-Path $PSScriptRoot 'obj'
New-Item -ItemType Directory -Force $obj | Out-Null
$libs = 'user32.lib gdi32.lib msimg32.lib ole32.lib oleaut32.lib shell32.lib advapi32.lib dwmapi.lib comctl32.lib uxtheme.lib uuid.lib'
$cmd = Join-Path $obj 'build.cmd'
@"
@call "$vs\VC\Auxiliary\Build\vcvars64.bat" >nul || exit /b 1
@cd /d "$PSScriptRoot"
@rc /nologo /fo obj\app.res app.rc || exit /b 1
@cl /nologo /std:c++17 /utf-8 /W3 /O2 /GL /MT /EHsc /Foobj\ BetterNotepad.cpp obj\app.res /Fe:BetterNotepad.exe /link /LTCG /SUBSYSTEM:WINDOWS /MANIFEST:NO $libs || exit /b 1
"@ | Out-File $cmd -Encoding ascii
& cmd /c $cmd
if ($LASTEXITCODE) { throw 'Build failed.' }
Write-Host "Built $PSScriptRoot\BetterNotepad.exe"
