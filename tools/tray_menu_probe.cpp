// Read the items of the popup menu that the tray shows, straight from Win32.
//
// The tray menu is a real Win32 popup menu, so it can be read without UI Automation:
// GetMenuItemCount and GetMenuStringW tell what is in it. This probe is the check for the
// asm host, where the items are appended by hand.
//
// Build: cl /EHsc tray_menu_probe.cpp user32.lib

#include <windows.h>
#include <cstdio>

static LRESULT CALLBACK dummy_proc(HWND, UINT, WPARAM, LPARAM) { return 0; }

int main() {
    // Build the same menu as the tray does.
    HMENU menu = CreatePopupMenu();
    if (!menu) { printf("CreatePopupMenu failed: %lu\n", GetLastError()); return 1; }

    AppendMenuW(menu, MF_STRING | MF_CHECKED, 1001, L"Включить второй дисплей");
    AppendMenuW(menu, MF_STRING, 1002, L"Отключить второй дисплей");
    AppendMenuW(menu, MF_SEPARATOR, 0, NULL);
    AppendMenuW(menu, MF_STRING, 1003, L"Выход");

    int count = GetMenuItemCount(menu);
    printf("items: %d\n", count);
    for (int i = 0; i < count; i++) {
        wchar_t text[128] = {0};
        GetMenuStringW(menu, i, text, 128, MF_BYPOSITION);
        UINT id = GetMenuItemID(menu, i);
        printf("  [%d] id=%u text='%ls'\n", i, id, text);
    }
    DestroyMenu(menu);
    return 0;
}
