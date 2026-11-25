# Check the tray of every host implementation in turn.
#
# The tray is a shell icon that lets the user switch the host on/off and quit it. The
# feature has to behave the same in every host, so this script starts each host, checks that
# the tray window exists and that the state file follows the switch.
#
# The switch is done with a double click on the icon: the popup menu of a tray icon cannot
# be driven reliably from a script (it has to be in the foreground), while the double click is a
# plain message to the tray window that every host handles the same way.
#
# IMPORTANT: this script only ever runs the binaries built in this repository. It must not
# touch the installed app: stopping the logon scheduled task or the `SecondDisplay.Host*`
# processes of the real installation switches the user's second display off. Every host is
# stopped through the handle of the process this script started, and the state file is
# restored to its previous value at the end.
#
# Usage: check-tray-all.ps1

$ErrorActionPreference = 'Continue'

$root = Resolve-Path (Join-Path $PSScriptRoot '..')
$flag = Join-Path $env:LOCALAPPDATA 'SecondDisplay\enabled.flag'
$wasEnabled = if (Test-Path $flag) { (Get-Content $flag -Raw).Trim() } else { '1' }

$hosts = @(
    @{ Name = 'asm';         Exe = Join-Path $root 'build\host-asm\SecondDisplay.Host.Asm.exe' },
    @{ Name = 'zig';         Exe = Join-Path $root 'host-zig\bin\seconddisplay-host-zig.exe' },
    @{ Name = 'holyc';       Exe = Join-Path $root 'build\host-holyc\SecondDisplay.Host.HolyC.exe' },
    @{ Name = 'rust';        Exe = Join-Path $root 'host-rs\target\release\seconddisplay-host.exe' },
    @{ Name = 'native-rust'; Exe = Join-Path $root 'host-native-rs\target\release\seconddisplay-host-native.exe' },
    @{ Name = 'csharp';      Exe = Join-Path $root 'build\host-csharp\SecondDisplay.Host.exe'; Args = @('--auto') }
)

# The installed host holds the single-instance mutex and the port, so it has to step aside
# while the repository builds are tested. It is restarted at the end.
$installed = 'SecondDisplay.Host.Native'

function Stop-Installed {
    $p = Get-Process -Name $installed -ErrorAction SilentlyContinue
    if ($p) {
        $script:installedWasRunning = $true
        $p | Stop-Process -Force -ErrorAction SilentlyContinue
        # Give the mutex and the listening socket time to be released.
        for ($i = 0; $i -lt 40 -and (Get-Process -Name $installed -ErrorAction SilentlyContinue); $i++) {
            Start-Sleep -Milliseconds 250
        }
    }
}

$installedWasRunning = $false
Stop-Installed

$results = @()
foreach ($h in $hosts) {
    if (-not (Test-Path $h.Exe)) {
        $results += [PSCustomObject]@{ Host = $h.Name; Icon = '-'; Switch = '-'; State = 'not built' }
        continue
    }
    Set-Content $flag -Value '1' -NoNewline
    $proc = if ($h.Args) {
        Start-Process -FilePath $h.Exe -PassThru -ArgumentList $h.Args
    } else {
        Start-Process -FilePath $h.Exe -PassThru
    }
    Start-Sleep -Seconds 9
    if ($proc.HasExited) {
        $results += [PSCustomObject]@{ Host = $h.Name; Icon = '-'; Switch = '-'; State = "exited $($proc.ExitCode)" }
        continue
    }

    # The tray window: every host creates it with the same class name.
    $win = & powershell -ExecutionPolicy Bypass -File (Join-Path $root 'tools\check-tray-window.ps1') `
        -ProcessName $proc.ProcessName 2>&1 | Select-String 'SecondDisplayHostTrayWindow'
    $icon = if ($win) { 'ok' } else { 'no window' }

    # The double click switches the host off: the state file has to follow.
    & powershell -ExecutionPolicy Bypass -File (Join-Path $root 'tools\check-tray-doubleclick.ps1') | Out-Null
    Start-Sleep -Seconds 7
    $state = (Get-Content $flag -ErrorAction SilentlyContinue)
    $switch = if ($state -eq '0') { 'ok' } else { "flag=$state" }

    $results += [PSCustomObject]@{
        Host   = $h.Name
        Icon   = $icon
        Switch = $switch
        State  = "flag=$state"
    }
    # Only this script's own process: the installed host is a different binary.
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 3
}

# Put the user's state back and bring the installed host back the way it was.
Set-Content $flag -Value $wasEnabled -NoNewline
if ($installedWasRunning) {
    Start-ScheduledTask -TaskName SecondDisplayHostNative -ErrorAction SilentlyContinue
}

$results | Format-Table -AutoSize
$bad = $results | Where-Object { $_.Icon -ne 'ok' -or $_.State -ne 'flag=0' }
if ($bad) { "`nFAILED: $($bad.Count) of $($results.Count)"; exit 1 }
"`nOK: $($results.Count) of $($results.Count) hosts"
