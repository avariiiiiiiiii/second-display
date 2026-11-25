# List the windows of the SecondDisplay host process, with their class names.
#
# The tray icon lives in a hidden window of the class SecondDisplayHostTrayWindow. This
# script finds the process and enumerates its windows, so a broken tray can be told apart
# from a window that simply was not created.
#
# Usage: check-tray-window.ps1 [-ProcessName SecondDisplay.Host.Asm]

param(
    [string]$ProcessName = 'SecondDisplay.Host.Asm'
)

Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;

public static class Win {
    public delegate bool EnumProc(IntPtr hwnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr parent, EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr hwnd, StringBuilder sb, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hwnd, StringBuilder sb, int max);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);

    public static List<string> WindowsOf(uint targetPid) {
        var result = new List<string>();
        EnumWindows((h, l) => {
            uint pid;
            GetWindowThreadProcessId(h, out pid);
            if (pid == targetPid) {
                var cls = new StringBuilder(256);
                GetClassName(h, cls, cls.Capacity);
                var txt = new StringBuilder(256);
                GetWindowText(h, txt, txt.Capacity);
                result.Add(string.Format("hwnd=0x{0:X} class='{1}' text='{2}' visible={3}",
                    h.ToInt64(), cls, txt, IsWindowVisible(h)));
            }
            return true;
        }, IntPtr.Zero);
        return result;
    }
}
'@

$procs = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue
if (-not $procs) {
    "PROCESS NOT FOUND: $ProcessName"
    exit 1
}
foreach ($p in $procs) {
    "PID $($p.Id) ($($p.ProcessName))"
    $wins = [Win]::WindowsOf([uint32]$p.Id)
    if ($wins.Count -eq 0) { "  (no top-level windows)" }
    foreach ($w in $wins) { "  $w" }
}
