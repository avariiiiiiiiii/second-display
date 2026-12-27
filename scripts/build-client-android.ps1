<#
  Build the native Android client (client-rs) for every supported ABI and copy the .so files
  into android/SecondDisplay/app/src/main/jniLibs/<abi>/.

  No absolute NDK paths are stored in the repo: the NDK is located via -NdkDir, ANDROID_HOME /
  ANDROID_SDK_ROOT, or android/SecondDisplay/local.properties (sdk.dir + ndk/<version>).
#>
[CmdletBinding()]
param(
    [string]$NdkDir = '',
    [string]$Api = '26'
)

$ErrorActionPreference = 'Stop'
$root = Resolve-Path (Join-Path $PSScriptRoot '..')
$clientDir = Join-Path $root 'client-rs'
$jniDir = Join-Path $root 'android\SecondDisplay\app\src\main\jniLibs'

function Find-Ndk {
    if ($NdkDir -and (Test-Path $NdkDir)) { return $NdkDir }
    $sdk = $env:ANDROID_HOME
    if (-not $sdk) { $sdk = $env:ANDROID_SDK_ROOT }
    if (-not $sdk) {
        $lp = Join-Path $root 'android\SecondDisplay\local.properties'
        if (Test-Path $lp) {
            $line = Select-String -Path $lp -Pattern '^\s*sdk\.dir\s*=\s*(.+)$' | Select-Object -First 1
            if ($line) { $sdk = ($line.Matches[0].Groups[1].Value.Trim() -replace '\\\\', '\' -replace '\\:', ':') }
        }
    }
    if ($sdk) {
        $candidates = @(
            (Join-Path $sdk 'ndk'),
            (Join-Path $env:LOCALAPPDATA 'Android\Sdk\ndk')
        )
        foreach ($c in $candidates) {
            if (Test-Path $c) {
                $d = Get-ChildItem $c -Directory | Sort-Object Name -Descending | Select-Object -First 1
                if ($d) { return $d.FullName }
            }
        }
    }
    throw "Android NDK not found. Pass -NdkDir or set ANDROID_HOME."
}

$ndk = Find-Ndk
Write-Host "NDK: $ndk" -ForegroundColor Gray
$bin = Join-Path $ndk 'toolchains\llvm\prebuilt\windows-x86_64\bin'
if (-not (Test-Path $bin)) { throw "NDK LLVM bin directory not found: $bin" }

$targets = @(
    @{ Triple = 'aarch64-linux-android';   Abi = 'arm64-v8a';   Linker = "aarch64-linux-android$Api-clang.cmd" },
    @{ Triple = 'armv7-linux-androideabi'; Abi = 'armeabi-v7a'; Linker = "armv7a-linux-androideabi$Api-clang.cmd" },
    @{ Triple = 'i686-linux-android';      Abi = 'x86';         Linker = "i686-linux-android$Api-clang.cmd" },
    @{ Triple = 'x86_64-linux-android';    Abi = 'x86_64';      Linker = "x86_64-linux-android$Api-clang.cmd" }
)

foreach ($t in $targets) {
    $linker = Join-Path $bin $t.Linker
    if (-not (Test-Path $linker)) { Write-Warning "Linker missing, skipping $($t.Abi): $linker"; continue }
    $envVar = 'CARGO_TARGET_' + ($t.Triple.ToUpper() -replace '-', '_') + '_LINKER'
    Set-Item -Path "Env:$envVar" -Value $linker
    Write-Host "Building client-rs for $($t.Triple) ($($t.Abi))..." -ForegroundColor Cyan
    & cargo build --release --manifest-path (Join-Path $clientDir 'Cargo.toml') --target $t.Triple
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed for $($t.Triple) ($LASTEXITCODE)" }
    $so = Join-Path $clientDir "target\$($t.Triple)\release\libseconddisplay_client.so"
    if (-not (Test-Path $so)) { throw "Built library not found: $so" }
    $outDir = Join-Path $jniDir $t.Abi
    New-Item -ItemType Directory -Force -Path $outDir | Out-Null
    Copy-Item $so (Join-Path $outDir 'libseconddisplay_client.so') -Force
    $kb = [math]::Round((Get-Item $so).Length / 1KB)
    Write-Host "  -> jniLibs\$($t.Abi)\libseconddisplay_client.so ($kb KB)" -ForegroundColor Green
}
Write-Host "DONE: Android client built for all ABIs." -ForegroundColor Green
