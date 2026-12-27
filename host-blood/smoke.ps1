# host-blood smoke test: check/test/build + live CLI verification.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$bloodBin = Join-Path $env:LOCALAPPDATA 'Programs\Blood\bin'
$env:Path = "$bloodBin;$env:Path"
$exe = Join-Path $root 'host-blood.exe'
$failures = 0

function Step($name, [scriptblock]$body) {
    Write-Host "== $name"
    try {
        & $body
        if ($LASTEXITCODE -ne 0 -and $null -ne $LASTEXITCODE) { throw "exit code $LASTEXITCODE" }
    } catch {
        Write-Host "FAIL: $name : $_"
        $script:failures++
    }
}

function ReadExact($stream, [byte[]]$arr, [int]$n) {
    $off = 0
    while ($off -lt $n) {
        $r = $stream.Read($arr, $off, $n - $off)
        if ($r -le 0) { return $false }
        $off += $r
    }
    return $true
}

function Send-Hello($stream) {
    $ms = New-Object System.IO.MemoryStream
    $bw = New-Object System.IO.BinaryWriter($ms)
    $bw.Write([byte]1); $bw.Write([uint32]16)
    $bw.Write([uint32]1920); $bw.Write([uint32]1080); $bw.Write([uint32]320); $bw.Write([uint32]60)
    $bw.Flush()
    $b = $ms.ToArray()
    $stream.Write($b, 0, $b.Length); $stream.Flush()
}

function Read-Packet($stream) {
    $hdr = New-Object byte[] 5
    if (-not (ReadExact $stream $hdr 5)) { return $null }
    $ty = $hdr[0]
    $len = [BitConverter]::ToUInt32($hdr, 1)
    $pay = New-Object byte[] $len
    if ($len -gt 0 -and -not (ReadExact $stream $pay ([int]$len))) { return $null }
    return @{ Type = $ty; Payload = $pay }
}

function Invoke-ListenClient([int]$secs, [bool]$streamMode, [string[]]$ExtraArgs = @(), [int]$MinKeyframes = 1, [int]$ExpectRefresh = 0, [int]$ExpectGpu = -1) {
    $outFile = Join-Path $env:TEMP ("sd_smoke_" + [guid]::NewGuid().ToString("N") + ".txt")
    $arg = if ($streamMode) { "--listen-stream-test" } else { "--listen-test" }
    $extra = if ($streamMode) { @("$secs") + $ExtraArgs } else { @("2") }
    $p = Start-Process -FilePath $exe -ArgumentList (@($arg) + $extra) -PassThru -RedirectStandardOutput $outFile -NoNewWindow
    $port = 0
    $deadline = (Get-Date).AddSeconds(10)
    while ((Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 100
        if (Test-Path $outFile) {
            $txt = Get-Content $outFile -Raw -ErrorAction SilentlyContinue
            if ($txt -match "LISTEN (\d+)") { $port = [int]$Matches[1]; break }
        }
    }
    if ($port -le 0) { try { $p.Kill() } catch {}; throw "no LISTEN line" }
    $c = New-Object System.Net.Sockets.TcpClient
    $c.Connect("127.0.0.1", $port)
    $c.ReceiveTimeout = 10000
    $s = $c.GetStream()
    Send-Hello $s
    $counts = @{}
    $videoPackets = 0; $videoBytes = 0; $videoPayload = 0; $keys = 0; $cursors = 0; $cursorBgra = 0; $pings = 0; $ready = $null
    $end = (Get-Date).AddSeconds($secs + 6)
    while ((Get-Date) -lt $end) {
        $pkt = Read-Packet $s
        if ($null -eq $pkt) { break }
        $ty = $pkt.Type; $pay = $pkt.Payload; $len = $pay.Length
        if (-not $counts.ContainsKey($ty)) { $counts[$ty] = 0 }
        $counts[$ty]++
        if ($ty -eq 2 -and $len -ge 13) {
            $ready = @([BitConverter]::ToUInt32($pay,0), [BitConverter]::ToUInt32($pay,4), [BitConverter]::ToUInt32($pay,8), $pay[12])
        } elseif ($ty -eq 0x10 -and $len -ge 9) {
            $videoPackets++; $videoPayload += $len
            if ($pay[8] -ne 0) { $keys++ }
        } elseif ($ty -eq 0x11 -and $len -ge 17) {
            $cursors++; $cursorBgra += ($len - 17)
        } elseif ($ty -eq 0x30) {
            $pings++
        }
    }
    $c.Close()
    $p.WaitForExit(8000) | Out-Null
    $hostOut = if (Test-Path $outFile) { (Get-Content $outFile -Raw) } else { "" }
    Remove-Item $outFile -ErrorAction SilentlyContinue
    $hostOut = $hostOut.Trim()
    Write-Host $hostOut
    if ($null -eq $ready) { throw "no READY packet" }
    if ($ready[3] -ne 2) { throw "READY codec != 2" }
    if (-not $streamMode) {
        if ($ready[0] -ne 1920 -or $ready[1] -ne 1280) { throw "listen-test READY dimensions unexpected: $($ready -join 'x')" }
        if ($pings -lt 1) { throw "no PING packet" }
        if ($hostOut -notmatch "READY sent") { throw "host did not print READY sent" }
        if ($null -ne $p.ExitCode -and $p.ExitCode -ne 0) { throw "host exit $($p.ExitCode)" }
        Write-Host "PASS listen-test: READY=$($ready[0])x$($ready[1])@$($ready[2]) codec=$($ready[3]) pings=$pings"
    } else {
        if ($ready[0] -le 0 -or $ready[1] -le 0) { throw "bad READY dimensions" }
        if ($videoPackets -le 0 -or $keys -le 0 -or $cursors -le 0) { throw "missing video/cursor (video=$videoPackets keys=$keys cursors=$cursors)" }
        if ($videoPayload -le ($videoPackets * 9)) { throw "video payload empty" }
        if ($hostOut -notmatch "streamed=true") { throw "host did not report streamed=true" }
        if ($hostOut -notmatch "enc_fault=0 cap_err=0") { throw "host reported encoder/capture fault" }
        if ($hostOut -notmatch "rebuilds=\d+ kf_forced=\d+") { throw "host did not report keyframe recovery stats" }
        if ($ExpectRefresh -gt 0 -and $ready[2] -ne $ExpectRefresh) { throw "READY refresh $($ready[2]) != $ExpectRefresh" }
        if ($keys -lt $MinKeyframes) { throw "expected >= $MinKeyframes keyframes, got $keys" }
        $gpuFrames = -1
        if ($hostOut -match "gpu_frames=(\d+)") { $gpuFrames = [int]$Matches[1] }
        if ($ExpectGpu -eq 1) {
            if ($hostOut -notmatch "gpu=1 ") { throw "GPU path not active" }
            if ($gpuFrames -le 0) { throw "gpu_frames is zero ($gpuFrames)" }
            if ($hostOut -notmatch "gpu_fallback=0") { throw "GPU path fell back to CPU" }
            if ($hostOut -notmatch "vpp_err=0") { throw "VPP reported errors" }
        } elseif ($ExpectGpu -eq 0) {
            if ($hostOut -notmatch "gpu=0 gpu_frames=0 gpu_fallback=0 vpp_err=0") { throw "expected CPU path (gpu=0 gpu_frames=0 gpu_fallback=0 vpp_err=0)" }
        }
        if ($null -ne $p.ExitCode -and $p.ExitCode -ne 0) { throw "host exit $($p.ExitCode)" }
        Write-Host "PASS listen-stream-test: READY=$($ready[0])x$($ready[1])@$($ready[2]) video=$videoPackets payloadBytes=$videoPayload keyframes=$keys cursors=$cursors cursorBgraBytes=$cursorBgra pings=$pings gpuFrames=$gpuFrames"
    }
}

Push-Location $root
try {
    Step "blood check" { & blood check 2>&1 | Write-Host; if ($LASTEXITCODE -ne 0) { throw "blood check failed" } }
    Step "blood test" { & blood test 2>&1 | Write-Host; if ($LASTEXITCODE -ne 0) { throw "blood test failed" } }
    Step "blood build" { & blood build blood_host.main -o host-blood.exe 2>&1 | Write-Host; if ($LASTEXITCODE -ne 0) { throw "blood build failed" } }
    Step "--version" {
        $v = & $exe --version
        Write-Host $v
        if ($LASTEXITCODE -ne 0 -or ($v -join " ") -notmatch "host-blood 1\.2\.0") { throw "unexpected version: $v" }
    }
    Step "--probe" { & $exe --probe | Write-Host; if ($LASTEXITCODE -ne 0) { throw "probe failed" } }
    Step "--dxgi-test" { & $exe --dxgi-test | Write-Host; if ($LASTEXITCODE -ne 0) { throw "dxgi-test failed" } }
    Step "--dxgi-capture-test" { & $exe --dxgi-capture-test | Write-Host; if ($LASTEXITCODE -ne 0) { throw "dxgi-capture-test failed" } }
    Step "--vdd-test" { & $exe --vdd-test | Write-Host; if ($LASTEXITCODE -ne 0) { throw "vdd-test failed" } }
    Step "--selftest-hevc" {
        $o = & $exe --selftest-hevc 12 | Write-Host
        if ($LASTEXITCODE -ne 0) { throw "selftest-hevc failed" }
    }
    Step "--tray-test" { & $exe --tray-test 1 | Write-Host; if ($LASTEXITCODE -ne 0) { throw "tray-test failed" } }
    Step "--selftest-gpu" {
        $o = & $exe --selftest-gpu 12
        $o | Write-Host
        if ($LASTEXITCODE -ne 0) { throw "selftest-gpu failed" }
        if (($o -join " ") -notmatch "ok=true") { throw "selftest-gpu did not report ok=true" }
    }
    Step "--listen-test client" { Invoke-ListenClient 2 $false }
    Step "--listen-stream-test client (GPU default)" { Invoke-ListenClient 6 $true @() 2 30 1 }
    Step "--listen-stream-test client (--cpu)" { Invoke-ListenClient 5 $true @("--cpu") 2 30 0 }
    Step "--listen-stream-test --fps 15 --bitrate 16" { Invoke-ListenClient 2 $true @("--fps","15","--bitrate","16") 1 15 1 }
} finally { Pop-Location }

if ($failures -gt 0) { Write-Host "SMOKE FAILED ($failures)"; exit 1 }
Write-Host "SMOKE OK"
exit 0
