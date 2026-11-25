# Find the SecondDisplay tray icon in the notification area and open its menu with a real
# right click.
#
# The popup menu of a tray icon needs the owner window to be in the foreground, and a hidden
# window cannot become the foreground one - so the menu has to be opened the way the user
# does it: a real click on the icon in the notification area.
#
# Usage: check-tray-click.ps1

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms

Add-Type @'
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class TrayWin {
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, IntPtr extra);
    public const uint RIGHTDOWN = 0x0008;
    public const uint RIGHTUP   = 0x0010;
    public const uint LEFTDOWN  = 0x0002;
    public const uint LEFTUP    = 0x0004;
}
'@

function Find-TrayButton {
    $shell = New-Object -ComObject Shell.Application
    # The notification area is the "TrayNotifyWnd" toolbar of the shell.
    $root = [System.Windows.Automation.AutomationElement]::RootElement
    $cond = New-Object System.Windows.Automation.PropertyCondition(
        [System.Windows.Automation.AutomationElement]::ClassNameProperty, 'Shell_TrayWnd')
    $tray = $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $cond)
    if ($null -eq $tray) { return $null }
    $btnCond = New-Object System.Windows.Automation.PropertyCondition(
        [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
        [System.Windows.Automation.ControlType]::Button)
    return $tray.FindAll([System.Windows.Automation.TreeScope]::Descendants, $btnCond)
}

$buttons = Find-TrayButton
if ($null -eq $buttons) { "NOTIFICATION AREA NOT FOUND"; exit 1 }
"buttons in the notification area: $($buttons.Count)"
$target = $null
foreach ($b in $buttons) {
    $n = $b.Current.Name
    "  - '$n' (class=$($b.Current.ClassName))"
    if ($n -like '*SecondDisplay*') { $target = $b }
}
if ($null -eq $target) { "TRAY ICON NOT VISIBLE (it may be in the overflow)"; exit 2 }

$r = $target.Current.BoundingRectangle
"icon at: $($r.X), $($r.Y), $($r.Width) x $($r.Height)"
[ TrayWin ]::SetCursorPos([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)) | Out-Null
Start-Sleep -Milliseconds 300
[ TrayWin ]::mouse_event([ TrayWin ]::RIGHTDOWN, 0, 0, 0, [IntPtr]::Zero)
[ TrayWin ]::mouse_event([ TrayWin ]::RIGHTUP, 0, 0, 0, [IntPtr]::Zero)
"right click sent"
Start-Sleep -Milliseconds 900

# The popup menu is a window of the class #32768.
$menuCond = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ClassNameProperty, '#32768')
$root = [System.Windows.Automation.AutomationElement]::RootElement
$menus = $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, $menuCond)
"popup menus: $($menus.Count)"
$itemCond = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
    [System.Windows.Automation.ControlType]::MenuItem)
foreach ($m in $menus) {
    $items = $m.FindAll([System.Windows.Automation.TreeScope]::Descendants, $itemCond)
    foreach ($i in $items) { "  item: '$($i.Current.Name)'" }
}
