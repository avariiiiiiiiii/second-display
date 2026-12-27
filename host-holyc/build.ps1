<#
  Build the HolyC host for SecondDisplay (MSVC x64).

  Uses the HolyC preprocessor (tools/holyc.py) and MSVC toolchain (vcvars64.bat -> cl).
  Output: build\host-holyc\SecondDisplay.Host.HolyC.exe

  Usage:
    powershell -ExecutionPolicy Bypass -File host-holyc\build.ps1
#>
param(
    [string]$Configuration = 'Release',
    [switch]$VerboseOutput
)

$ErrorActionPreference = 'Stop'

$root = Resolve-Path (Join-Path $PSScriptRoot '..')
$srcHC = Join-Path $root 'host-holyc\src\host.HC'
$outDir = Join-Path $root 'build\host-holyc'
$exe = Join-Path $outDir 'SecondDisplay.Host.HolyC.exe'
$holycPy = Join-Path $root 'host-holyc\tools\holyc.py'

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

Write-Host "=== Building SecondDisplay HolyC Host ===" -ForegroundColor Cyan
Write-Host "Source: $srcHC"
Write-Host "Target: $exe"

$vFlag = if ($VerboseOutput) { "-v" } else { "" }

python $holycPy $srcHC -o $exe --vcvars $vcvars $vFlag

if ($LASTEXITCODE -ne 0 -or -not (Test-Path $exe)) {
    throw "HolyC build failed with exit code $LASTEXITCODE"
}

$fileInfo = Get-Item $exe
Write-Host ("SUCCESS: Built {0} ({1:N0} bytes)" -f $exe, $fileInfo.Length) -ForegroundColor Green

# The tray icon: the host looks for seconddisplay.ico next to its executable.
$icon = Join-Path $root 'assets\seconddisplay.ico'
if (Test-Path $icon) {
    Copy-Item $icon (Join-Path $outDir 'seconddisplay.ico') -Force
} else {
    Write-Warning "Tray icon not found: $icon - the host will use the default icon."
}
