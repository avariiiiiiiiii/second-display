# Double click the tray icon of the running host.
#
# The double click toggles the host on/off, which is the simplest way to drive the tray from
# a script: it is a plain message to the tray window that every host handles the same way.
# The popup menu of a tray icon cannot be driven reliably from a script - it has to be in the
# foreground, and a script has no way to give it that focus.
#
# Usage: check-tray-doubleclick.ps1

Add-Type @'
using System;
using System.Runtime.InteropServices;

public static class TrayClick {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string cls, string name);
    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
}
'@

$hwnd = [TrayClick]::FindWindow('SecondDisplayHostTrayWindow', 'SecondDisplay')
if ($hwnd -eq [IntPtr]::Zero) {
    $hwnd = [TrayClick]::FindWindow('SecondDisplayHostTrayWindow', $null)
}
if ($hwnd -eq [IntPtr]::Zero) {
    "TRAY WINDOW NOT FOUND"
    exit 1
}

# The shell sends WM_TRAY_CALLBACK (WM_APP + 1) and puts the mouse event into the low word
# of lParam; the high word carries the icon id.
$WM_TRAY_CALLBACK = 0x8001
$WM_LBUTTONDBLCLK = 0x0203
$iconId = 1
$lParam = [IntPtr](($iconId -shl 16) -bor $WM_LBUTTONDBLCLK)
[TrayClick]::PostMessage($hwnd, $WM_TRAY_CALLBACK, [IntPtr]::Zero, $lParam) | Out-Null
"double click sent to $hwnd"
