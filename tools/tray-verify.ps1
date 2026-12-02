# Verify that the tray icon is really held by the shell, from the outside.
#
# A hidden tray window alone proves nothing: an icon shows up only when Shell_NotifyIcon(NIM_ADD)
# succeeded and the shell keeps it. Shell_NotifyIconGetRect returns the icon's screen rectangle
# exactly when the shell holds that (window, id) pair, so it is the definitive check - unlike
# UI Automation, which does not see the notification area on current Windows 11 builds.
#
# Usage: tray-verify.ps1 [-ProcessName SecondDisplay.Host.Native]

param([string]$ProcessName = 'SecondDisplay.Host.Native', [int]$WaitSeconds = 1)

Add-Type @'
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public static class TrayShell {
    [StructLayout(LayoutKind.Sequential)]
    public struct NIDI { public uint cbSize; public IntPtr hWnd; public uint uID; public Guid guidItem; }
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    [DllImport("shell32.dll")] public static extern int Shell_NotifyIconGetRect(ref NIDI id, out RECT r);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int m);

    public delegate bool EnumProc(IntPtr h, IntPtr l);

    public static List<IntPtr> TrayWindowsOf(uint pid) {
        var found = new List<IntPtr>();
        EnumWindows((h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid) {
                var c = new StringBuilder(128); GetClassName(h, c, c.Capacity);
                if (c.ToString() == "SecondDisplayHostTrayWindow") found.Add(h);
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static string IconRect(IntPtr hwnd) {
        var id = new NIDI { cbSize = (uint)Marshal.SizeOf(typeof(NIDI)), hWnd = hwnd, uID = 1, guidItem = Guid.Empty };
        RECT r;
        int hr = Shell_NotifyIconGetRect(ref id, out r);
        if (hr != 0) return string.Format("NO ICON in the notification area (hr=0x{0:X8})", hr);
        return string.Format("ICON present at ({0},{1})-({2},{3}), {4}x{5} px",
            r.Left, r.Top, r.Right, r.Bottom, r.Right - r.Left, r.Bottom - r.Top);
    }
}
'@

Start-Sleep -Seconds $WaitSeconds

$procs = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue
if (-not $procs) { "PROCESS NOT RUNNING: $ProcessName"; exit 1 }

foreach ($p in $procs) {
    "process $($p.ProcessName) pid $($p.Id)"
    $wins = [TrayShell]::TrayWindowsOf([uint32]$p.Id)
    if ($wins.Count -eq 0) { "  no tray window (class SecondDisplayHostTrayWindow)"; exit 2 }
    foreach ($w in $wins) { "  tray window hwnd=" + $w.ToInt64() + " -> " + [TrayShell]::IconRect($w) }
}
