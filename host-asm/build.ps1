<#
  Build the assembly host (MASM x64).

  Uses the Visual Studio Build Tools toolchain: vcvars64.bat -> ml64 -> link.
  Output: build\host-asm\SecondDisplay.Host.Asm.exe

  Usage:
    powershell -ExecutionPolicy Bypass -File host-asm\build.ps1
#>
param([string]$Configuration = 'Release')

$ErrorActionPreference = 'Stop'

$root = Resolve-Path (Join-Path $PSScriptRoot '..')
$asmSrc = Join-Path $root 'host-asm\src\main.asm'
$outDir = Join-Path $root 'build\host-asm'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$vcvars = $null
$vf = @(
    'C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat',
    'C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat',
    'C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Auxiliary\Build\vcvars64.bat',
    'C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat',
    'C:\Program Files\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat',
    'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
)
foreach ($p in $vf) { if (Test-Path $p) { $vcvars = $p; break } }
if (-not $vcvars) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (Test-Path $vswhere) {
        $inst = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
        if ($inst) {
            $cand = Join-Path $inst.Trim() 'VC\Auxiliary\Build\vcvars64.bat'
            if (Test-Path $cand) { $vcvars = $cand }
        }
    }
}
if (-not $vcvars) { throw "vcvars64.bat not found (install Visual Studio Build Tools with C++ workload)." }

$obj = Join-Path $outDir 'main.obj'
$exe = Join-Path $outDir 'SecondDisplay.Host.Asm.exe'

& cmd /c "call `"$vcvars`" >nul && ml64 /nologo /c /Fo`"$obj`" `"$asmSrc`" && link /nologo /SUBSYSTEM:WINDOWS /ENTRY:mainCRTStartup /OUT:`"$exe`" `"$obj`" kernel32.lib psapi.lib user32.lib gdi32.lib ws2_32.lib ole32.lib shell32.lib dxgi.lib d3d11.lib mfplat.lib windowsapp.lib libcmt.lib libcpmt.lib libvcruntime.lib libucrt.lib /MANIFEST:EMBED `"/MANIFESTUAC:level='requireAdministrator' uiAccess='false'`""
if ($LASTEXITCODE -ne 0) { throw "assembly build failed ($LASTEXITCODE)" }

# The tray icon: the host looks for seconddisplay.ico next to its executable.
$icon = Join-Path $root 'assets\seconddisplay.ico'
if (Test-Path $icon) {
    Copy-Item $icon (Join-Path $outDir 'seconddisplay.ico') -Force
} else {
    Write-Warning "Tray icon not found: $icon - the host will use the default icon."
}

Write-Host "DONE: $exe" -ForegroundColor Green
