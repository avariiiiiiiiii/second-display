$ErrorActionPreference = 'Stop'

# Build a standalone repro of the asm host's tray class registration.
# The repro is linked exactly like the host (same subsystem, entry point and libraries),
# so the only difference between "registers" and "fails with 998" is the code itself.

$root = Resolve-Path (Join-Path $PSScriptRoot '..')
$src = Join-Path $root 'tools\reg_repro.asm'
$outDir = Join-Path $env:TEMP 'seconddisplay-repro'
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

$vcvars = 'C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
if (-not (Test-Path $vcvars)) { throw "vcvars64.bat not found: $vcvars" }

$obj = Join-Path $outDir 'reg_repro.obj'
$exe = Join-Path $outDir 'reg_repro.exe'

# The host is linked with /ENTRY:mainCRTStartup, so the C runtime calls its `main`.
# The entry point is a parameter: the same repro is built both ways to see whether the
# CRT startup is what breaks the registration.
$entry = if ($args.Count -gt 0) { $args[0] } else { 'main' }

& cmd /c "call `"$vcvars`" >nul && ml64 /nologo /c /Fo`"$obj`" `"$src`" && link /nologo /SUBSYSTEM:WINDOWS /ENTRY:$entry /OUT:`"$exe`" `"$obj`" kernel32.lib user32.lib gdi32.lib ws2_32.lib ole32.lib shell32.lib dxgi.lib d3d11.lib mfplat.lib windowsapp.lib libcmt.lib libcpmt.lib libvcruntime.lib libucrt.lib /MANIFEST:EMBED"
if ($LASTEXITCODE -ne 0) { throw "repro build failed ($LASTEXITCODE)" }

Write-Host "DONE: $exe (entry=$entry)" -ForegroundColor Green
