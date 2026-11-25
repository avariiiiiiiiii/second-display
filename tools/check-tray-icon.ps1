# Find the SecondDisplay tray icon through UI Automation and report its name.
#
# The asm host's tray icon was fixed by aligning the UTF-16 class name: RegisterClassW
# refuses a class name at an odd address with ERROR_INVALID_ACCESS (998), so the icon
# never appeared. This script looks for the icon in the shell's notification area and
# reports what it finds, so a fix can be verified from the outside.

Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

$root = [System.Windows.Automation.AutomationElement]::RootElement
$all = $root.FindAll(
    [System.Windows.Automation.TreeScope]::Descendants,
    [System.Windows.Automation.Condition]::TrueCondition)

$hits = 0
foreach ($e in $all) {
    try {
        $name = $e.Current.Name
        $cls = $e.Current.ClassName
        $auto = $e.Current.AutomationId
        if ($name -like '*SecondDisplay*' -or $auto -like '*SecondDisplay*') {
            "FOUND name='$name' class='$cls' automationId='$auto'"
            $hits++
        }
    } catch { }
}
"elements scanned: $($all.Count)"
"matches: $hits"
