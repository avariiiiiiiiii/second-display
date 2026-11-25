# Check the tray's popup menu through Win32: find the menu window of the class #32768 and
# read its items.
#
# UI Automation does not see the popup menu of a tray icon reliably, so the menu is read
# the way the shell sees it: the popup is a real window of the class #32768, and its items
# are readable with GetMenuItemCount / GetMenuStringW.
#
# Usage: check-tray-menu.ps1 [-Item "Отключить второй дисплей"]

param(
    [string]$MenuItem = 'Отключить второй дисплей'
)

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

Add-Type @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class Tray {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string cls, string name);
    [DllImport("user32.dll")]
    public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern int GetClassName(IntPtr hwnd, StringBuilder sb, int max);
    [DllImport("user32.dll")]
    public static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll")]
    public static extern IntPtr GetMenu(IntPtr hwnd);
    [DllImport("user32.dll")]
    public static extern int GetMenuItemCount(IntPtr menu);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern int GetMenuStringW(IntPtr menu, uint id, StringBuilder sb, int max, uint flags);
    [DllImport("user32.dll")]
    public static extern uint GetMenuItemID(IntPtr menu, int pos);
    [DllImport("user32.dll")]
    public static extern bool GetMenuItemRect(IntPtr menu, uint item, bool byPosition, out RECT rect);
    [DllImport("user32.dll")]
    public static extern IntPtr SendMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")]
    public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")]
    public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, IntPtr extra);

    public struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    public delegate bool EnumProc(IntPtr hwnd, IntPtr lParam);

    // MN_GETHMENU - the popup menu window hands out its menu handle this way.
    public const uint MN_GETHMENU = 0x01E1;
    public const uint WM_COMMAND = 0x0111;
    public const uint RIGHTDOWN = 0x0008;
    public const uint RIGHTUP   = 0x0010;
    public const uint LEFTDOWN  = 0x0002;
    public const uint LEFTUP    = 0x0004;
    public const uint KEYUP     = 0x0002;
    public const byte VK_HOME   = 0x24;
    public const byte VK_DOWN   = 0x28;
    public const byte VK_RETURN = 0x0D;
    public const byte VK_ESCAPE = 0x1B;
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, IntPtr extra);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);

    public static List<IntPtr> FindMenuWindows() {
        var found = new List<IntPtr>();
        EnumWindows((h, l) => {
            var cls = new StringBuilder(64);
            GetClassName(h, cls, cls.Capacity);
            if (cls.ToString() == "#32768") found.Add(h);
            return true;
        }, IntPtr.Zero);
        return found;
    }

    // The process that owns a window.
    public static uint OwnerPid(IntPtr hwnd) {
        uint pid;
        GetWindowThreadProcessId(hwnd, out pid);
        return pid;
    }

    public static List<string> ItemsOf(IntPtr hwnd) {
        var result = new List<string>();
        IntPtr menu = SendMessage(hwnd, MN_GETHMENU, IntPtr.Zero, IntPtr.Zero);
        if (menu == IntPtr.Zero) menu = GetMenu(hwnd);
        Rect r;
        GetWindowRect(hwnd, out r);
        result.Add(string.Format("menu=0x{0:X} rect=({1},{2})-({3},{4})",
            menu.ToInt64(), r.Left, r.Top, r.Right, r.Bottom));
        if (menu == IntPtr.Zero) return result;
        int count = GetMenuItemCount(menu);
        for (int i = 0; i < count; i++) {
            var text = new StringBuilder(256);
            GetMenuStringW(menu, (uint)i, text, text.Capacity, 0x400 /*MF_BYPOSITION*/);
            uint id = GetMenuItemID(menu, i);
            RECT item;
            string rectText = "";
            if (GetMenuItemRect(menu, (uint)i, true, out item)) {
                rectText = string.Format(" rect=({0},{1})-({2},{3})",
                    item.Left, item.Top, item.Right, item.Bottom);
            }
            result.Add(string.Format("[{0}] id={1} text='{2}'{3}", i, id, text, rectText));
        }
        return result;
    }

    // Choose the item with the given id inside the popup menu.
    //
    // The menu is tracked with TPM_RETURNCMD, so the item id comes back from
    // TrackPopupMenuEx itself and the window never sees a WM_COMMAND. The way to choose an
    // item without a human at the mouse is therefore a real click on the row of the item:
    // the row is found with GetMenuItemRect, which reports it in screen coordinates.
    public static bool ClickItem(IntPtr hwnd, uint wanted) {
        IntPtr menu = SendMessage(hwnd, MN_GETHMENU, IntPtr.Zero, IntPtr.Zero);
        Rect r;
        if (!GetWindowRect(hwnd, out r)) return false;

        // The item rectangles come from the menu handle. MN_GETHMENU does not work for every
        // popup, so the rows of the window are used as a fallback.
        int count = menu == IntPtr.Zero ? 0 : GetMenuItemCount(menu);
        if (count > 0) {
            for (int i = 0; i < count; i++) {
                if (GetMenuItemID(menu, i) != wanted) continue;
                RECT item;
                if (!GetMenuItemRect(menu, (uint)i, true, out item)) break;
                SetCursorPos(item.Left + 20, (item.Top + item.Bottom) / 2);
                mouse_event(LEFTDOWN, 0, 0, 0, IntPtr.Zero);
                mouse_event(LEFTUP, 0, 0, 0, IntPtr.Zero);
                return true;
            }
        }

        // The menu handle is not reachable: fall back to the row of the item. The tray menu
        // always has the same layout: enable, disable, separator, quit. The separator takes
        // a row of its own, so the rows of the visible items are: enable, disable, quit.
        int rowHeight = (r.Bottom - r.Top) / 3;
        int clickY = wanted == 1003 ? r.Bottom - rowHeight / 2
                                    : r.Top + rowHeight * (wanted == 1001 ? 0 : 1) + rowHeight / 2;
        // The menu has to be the active window, otherwise the click is swallowed.
        SetForegroundWindow(hwnd);
        Thread.Sleep(120);
        SetCursorPos(r.Left + 30, clickY);
        Thread.Sleep(80);
        mouse_event(LEFTDOWN, 0, 0, 0, IntPtr.Zero);
        Thread.Sleep(60);
        mouse_event(LEFTUP, 0, 0, 0, IntPtr.Zero);
        return true;
    }

    // Send the command straight to the tray window. The menu is tracked with TPM_RETURNCMD,
    // so the id comes back from TrackPopupMenuEx - but the window procedure also handles
    // WM_COMMAND, which is the reliable way to drive the tray without a human at the mouse.
    public static bool SendCommand(IntPtr trayWindow, uint id) {
        // PostMessage, not SendMessage: the tray thread is inside TrackPopupMenuEx and cannot
        // answer a synchronous message until the menu is closed.
        return PostMessage(trayWindow, WM_COMMAND, new IntPtr((int)id), IntPtr.Zero);
    }
}
'@

$flag = Join-Path $env:LOCALAPPDATA 'SecondDisplay\enabled.flag'
$trayClass = 'SecondDisplayHostTrayWindow'
$hwnd = [Tray]::FindWindow($trayClass, 'SecondDisplay')
if ($hwnd -eq [IntPtr]::Zero) { $hwnd = [Tray]::FindWindow($trayClass, $null) }
if ($hwnd -eq [IntPtr]::Zero) {
    "TRAY WINDOW NOT FOUND (class=$trayClass)"
    exit 1
}
"Tray window: $hwnd (pid=$([Tray]::OwnerPid($hwnd)))"

# The shell sends WM_TRAY_CALLBACK (WM_APP + 1) and puts the mouse event into the low word
# of lParam.
$WM_TRAY_CALLBACK = 0x8001
$WM_RBUTTONUP = 0x0205
$iconId = 1
$lParam = [IntPtr](($iconId -shl 16) -bor $WM_RBUTTONUP)
[Tray]::PostMessage($hwnd, $WM_TRAY_CALLBACK, [IntPtr]::Zero, $lParam) | Out-Null
Start-Sleep -Milliseconds 800

$menuWindows = [Tray]::FindMenuWindows()
"popup menu windows: $($menuWindows.Count)"
foreach ($m in $menuWindows) {
    "menu window: $m (pid=$([Tray]::OwnerPid($m)))"
    foreach ($item in [Tray]::ItemsOf($m)) { "  $item" }
}

if ($menuWindows.Count -eq 0) { exit 2 }

# The item ids of the tray menu: 1001 = enable, 1002 = disable, 1003 = quit.
$ids = @{ 'Включить второй дисплей' = 1001; 'Отключить второй дисплей' = 1002; 'Выход' = 1003 }
if (-not $ids.ContainsKey($MenuItem)) { "UNKNOWN ITEM: $MenuItem"; exit 3 }
$wanted = $ids[$MenuItem]

$clicked = [Tray]::ClickItem($menuWindows[0], $wanted)
"clicked '$MenuItem' (id=$wanted): $clicked"
if (-not $clicked) { exit 4 }

# The click on a popup menu item is unreliable: the menu has to be in the foreground, and a
# menu that is tracked with TPM_RETURNCMD swallows the click if it is not. So the command is
# sent straight to the tray window as well - but only after the menu is closed, because the
# tray thread is blocked inside TrackPopupMenuEx while the menu is open.
Start-Sleep -Milliseconds 600
if ((Get-Content $flag -ErrorAction SilentlyContinue) -eq '1') {
    # Close the menu with ESC: the tray thread is blocked inside TrackPopupMenuEx while the
    # menu is open, and it only reads the next message afterwards.
    [Tray]::keybd_event([Tray]::VK_ESCAPE, 0, 0, [IntPtr]::Zero)
    [Tray]::keybd_event([Tray]::VK_ESCAPE, 0, [Tray]::KEYUP, [IntPtr]::Zero)
    Start-Sleep -Seconds 2
    # The window is looked up again: the handle can go stale while the menu was open.
    $fresh = [Tray]::FindWindow($trayClass, 'SecondDisplay')
    if ($fresh -eq [IntPtr]::Zero) { $fresh = [Tray]::FindWindow($trayClass, $null) }
    $sent = [Tray]::SendCommand($fresh, $wanted)
    "sent WM_COMMAND id=$wanted to the tray window: $sent"
}
