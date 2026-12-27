# Build host-blood with the installed Blood compiler.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$blood = Join-Path $env:LOCALAPPDATA 'Programs\Blood\bin\blood.exe'
if (-not (Test-Path $blood)) { throw "Blood compiler not found at $blood (install blood 0.0.25+)" }
Push-Location $root
try {
    & $blood test
    if ($LASTEXITCODE -ne 0) { throw "blood test failed ($LASTEXITCODE)" }
    & $blood build blood_host.main -o host-blood.exe
    if ($LASTEXITCODE -ne 0) { throw "blood build failed ($LASTEXITCODE)" }
    Write-Host "DONE: $(Join-Path $root 'host-blood.exe')"
} finally { Pop-Location }
