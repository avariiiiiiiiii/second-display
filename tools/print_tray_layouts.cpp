// Prints the exact layout of the tray-related Win32 structures for x64.
//
// The tray icon needs NOTIFYICONDATAW, WNDCLASSEXW and MSG. Their field order
// is taken from the SDK headers (shellapi.h / winuser.h), but the offsets and
// sizes are verified here with the compiler so no host implementation has to
// trust a hand-written layout.
//
// Build & run (VS Build Tools):
//   cl /nologo /EHsc /W3 print_tray_layouts.cpp && print_tray_layouts.exe

#include <windows.h>
#include <shellapi.h>
#include <cstdio>

#define FIELD(t, f) std::printf("  %-20s offset=%3zu size=%3zu\n", #f, offsetof(t, f), sizeof(((t*)0)->f))

int main()
{
    std::printf("NOTIFYICONDATAW size=%zu align=%zu\n", sizeof(NOTIFYICONDATAW), alignof(NOTIFYICONDATAW));
    FIELD(NOTIFYICONDATAW, cbSize);
    FIELD(NOTIFYICONDATAW, hWnd);
    FIELD(NOTIFYICONDATAW, uID);
    FIELD(NOTIFYICONDATAW, uFlags);
    FIELD(NOTIFYICONDATAW, uCallbackMessage);
    FIELD(NOTIFYICONDATAW, hIcon);
    FIELD(NOTIFYICONDATAW, szTip);
    FIELD(NOTIFYICONDATAW, dwState);
    FIELD(NOTIFYICONDATAW, dwStateMask);
    FIELD(NOTIFYICONDATAW, szInfo);
    FIELD(NOTIFYICONDATAW, uVersion);
    FIELD(NOTIFYICONDATAW, szInfoTitle);
    FIELD(NOTIFYICONDATAW, dwInfoFlags);
    FIELD(NOTIFYICONDATAW, guidItem);
    FIELD(NOTIFYICONDATAW, hBalloonIcon);

    std::printf("\nWNDCLASSEXW size=%zu align=%zu\n", sizeof(WNDCLASSEXW), alignof(WNDCLASSEXW));
    FIELD(WNDCLASSEXW, cbSize);
    FIELD(WNDCLASSEXW, style);
    FIELD(WNDCLASSEXW, lpfnWndProc);
    FIELD(WNDCLASSEXW, cbClsExtra);
    FIELD(WNDCLASSEXW, cbWndExtra);
    FIELD(WNDCLASSEXW, hInstance);
    FIELD(WNDCLASSEXW, hIcon);
    FIELD(WNDCLASSEXW, hCursor);
    FIELD(WNDCLASSEXW, hbrBackground);
    FIELD(WNDCLASSEXW, lpszMenuName);
    FIELD(WNDCLASSEXW, lpszClassName);
    FIELD(WNDCLASSEXW, hIconSm);

    std::printf("\nMSG size=%zu align=%zu\n", sizeof(MSG), alignof(MSG));
    FIELD(MSG, hwnd);
    FIELD(MSG, message);
    FIELD(MSG, wParam);
    FIELD(MSG, lParam);
    FIELD(MSG, time);
    FIELD(MSG, pt);

    std::printf("\nconstants:\n");
    std::printf("  NIM_ADD=%u NIM_MODIFY=%u NIM_DELETE=%u NIM_SETVERSION=%u\n",
                NIM_ADD, NIM_MODIFY, NIM_DELETE, NIM_SETVERSION);
    std::printf("  NIF_MESSAGE=%u NIF_ICON=%u NIF_TIP=%u NIF_STATE=%u NIF_SHOWTIP=%u\n",
                NIF_MESSAGE, NIF_ICON, NIF_TIP, NIF_STATE, NIF_SHOWTIP);
    std::printf("  NIS_HIDDEN=%u\n", NIS_HIDDEN);
    std::printf("  WM_COMMAND=%u WM_RBUTTONUP=%u WM_LBUTTONDBLCLK=%u WM_DESTROY=%u WM_CLOSE=%u\n",
                WM_COMMAND, WM_RBUTTONUP, WM_LBUTTONDBLCLK, WM_DESTROY, WM_CLOSE);
    std::printf("  NOTIFYICON_VERSION_4=%u\n", NOTIFYICON_VERSION_4);
    std::printf("  MF_STRING=%u MF_SEPARATOR=%u MF_CHECKED=%u MF_UNCHECKED=%u MF_DISABLED=%u MF_GRAYED=%u\n",
                MF_STRING, MF_SEPARATOR, MF_CHECKED, MF_UNCHECKED, MF_DISABLED, MF_GRAYED);
    std::printf("  TPM_RIGHTBUTTON=%u TPM_RETURNCMD=%u TPM_NONOTIFY=%u\n",
                TPM_RIGHTBUTTON, TPM_RETURNCMD, TPM_NONOTIFY);
    std::printf("  IMAGE_ICON=%u LR_LOADFROMFILE=%u LR_DEFAULTSIZE=%u\n",
                IMAGE_ICON, LR_LOADFROMFILE, LR_DEFAULTSIZE);
    return 0;
}
