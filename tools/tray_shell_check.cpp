// Check that the shell really has the tray icon: ask the shell's notification area for the
// icons it holds, and report the ones that belong to our window.
//
// The shell keeps the icons in the "TrayNotifyWnd" toolbar of the taskbar, so the toolbar
// buttons are the icons. This probe reads the button texts of that toolbar.
//
// Build: cl /EHsc tray_shell_check.cpp user32.lib shell32.lib comctl32.lib

#include <windows.h>
#include <commctrl.h>
#include <shellapi.h>
#include <cstdio>
#include <string>
#include <vector>

int main() {
    HWND tray = FindWindowA("Shell_TrayWnd", NULL);
    if (!tray) { printf("Shell_TrayWnd not found\n"); return 1; }

    HWND notify = FindWindowExA(tray, NULL, "TrayNotifyWnd", NULL);
    if (!notify) { printf("TrayNotifyWnd not found\n"); return 1; }

    // The toolbar of the notification area.
    HWND toolbar = NULL;
    HWND child = GetWindow(notify, GW_CHILD);
    while (child) {
        wchar_t cls[64] = {0};
        GetClassNameW(child, cls, 64);
        if (wcscmp(cls, L"ToolbarWindow32") == 0) { toolbar = child; break; }
        child = GetWindow(child, GW_HWNDNEXT);
    }
    if (!toolbar) { printf("notification toolbar not found\n"); return 1; }

    int count = SendMessageW(toolbar, TB_BUTTONCOUNT, 0, 0);
    printf("icons in the notification area: %d\n", count);

    int hits = 0;
    for (int i = 0; i < count; i++) {
        TBBUTTON tb{};
        if (!SendMessageW(toolbar, TB_GETBUTTON, (WPARAM)i, (LPARAM)&tb)) continue;
        // The command id carries the icon id and the notification area.
        WORD id = LOWORD(tb.idCommand);
        wchar_t text[256] = {0};
        SendMessageW(toolbar, TB_GETBUTTONTEXTW, (WPARAM)id, (LPARAM)text);
        // The window of the icon: it is stored in the button's dwData.
        DWORD_PTR data = tb.dwData;
        if (text[0]) {
            printf("  [%d] id=0x%04X text='%ls' dwData=0x%llX\n", i, id, text,
                   (unsigned long long)data);
        }
        if (wcsstr(text, L"SecondDisplay") != nullptr) hits++;
    }
    printf("SecondDisplay icons: %d\n", hits);
    return hits > 0 ? 0 : 2;
}
