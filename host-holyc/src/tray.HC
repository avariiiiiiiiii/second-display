// SecondDisplay host, HolyC port - system tray icon.
//
// The tray lets the user switch the host on/off and quit it without killing the process
// from the task manager. Built directly on the shell API (Shell_NotifyIconW + a hidden
// message window), the same way the C# host does it, so the tray behaves identically in
// every host implementation (C#, Rust, native Rust, asm, HolyC, Zig).

#define WM_TRAY_CALLBACK   (WM_APP + 1)
#define WM_CONTEXTMENU_MSG 0x007B
#define IDM_ENABLED        1001
#define IDM_DISABLED       1002
#define IDM_QUIT           1003

#define TRAY_WNDCLASS_NAME L"SecondDisplayHostTrayWindow"

// The command the tray produced; the host's main loop picks it up.
static int g_tray_cmd = 0;        // 0 = none, 1 = enable, 2 = disable, 3 = quit
static int g_tray_enabled = TRUE; // the current power state
static HWND g_tray_hwnd = NULL;
static HICON g_tray_icon = NULL;

// The power state lives in %LOCALAPPDATA%\SecondDisplay\enabled.flag, so it survives a
// restart - the same file the C# and Rust hosts use.
static void TraySaveState()
{
    char path[MAX_PATH];
    char *base = getenv("LOCALAPPDATA");
    if (!base) return;
    strcpy(path, base);
    strcat(path, "\\SecondDisplay\\enabled.flag");
    // the directory has to exist
    char dir[MAX_PATH];
    strcpy(dir, base);
    strcat(dir, "\\SecondDisplay");
    CreateDirectoryA(dir, NULL);
    HANDLE f = CreateFileA(path, GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS,
                           FILE_ATTRIBUTE_NORMAL, NULL);
    if (f == INVALID_HANDLE_VALUE) return;
    const char text[2] = { g_tray_enabled ? '1' : '0', 0 };
    DWORD written = 0;
    WriteFile(f, text, 1, &written, NULL);
    CloseHandle(f);
}

static void TraySetCommand(int cmd)
{
    g_tray_cmd = cmd;
}

// Take the pending tray command (0 = none).
static int TrayTakeCommand()
{
    int c = g_tray_cmd;
    g_tray_cmd = 0;
    return c;
}

static void TraySetEnabled(int enabled)
{
    g_tray_enabled = enabled;
    if (!g_tray_hwnd) return;
    NOTIFYICONDATAW data;
    MemSet(&data, 0, sizeof(data));
    data.cbSize = sizeof(data);
    data.hWnd = g_tray_hwnd;
    data.uID = 1;
    data.uFlags = NIF_TIP;
    if (enabled)
        wcscpy(data.szTip, L"SecondDisplay: включено (второй дисплей активен)");
    else
        wcscpy(data.szTip, L"SecondDisplay: выключено (второй дисплей отключён)");
    Shell_NotifyIconW(NIM_MODIFY, &data);
}

// The icon ships next to the executable (the installer copies it there).
static HICON TrayLoadIcon()
{
    char exe_path[MAX_PATH];
    GetModuleFileNameA(NULL, exe_path, MAX_PATH);
    char *slash = strrchr(exe_path, '\\');
    if (slash) slash[1] = 0;
    else exe_path[0] = 0;

    // The wide path is built by hand: the ASCII path is converted in place.
    // The buffer holds the executable path AND the file name that is appended to it,
    // so it needs room for both.
    int need = MultiByteToWideChar(CP_ACP, 0, exe_path, -1, NULL, 0);
    if (need <= 0) return NULL;
    const wchar_t *icon_name = L"seconddisplay.ico";
    wchar_t *wide_exe = (wchar_t *)MAlloc((need + wcslen(icon_name) + 1) * sizeof(wchar_t));
    MultiByteToWideChar(CP_ACP, 0, exe_path, -1, wide_exe, need);
    wcscpy(wide_exe + wcslen(wide_exe), icon_name);
    HICON icon = (HICON)LoadImageW(NULL, wide_exe, IMAGE_ICON, 0, 0, LR_LOADFROMFILE | LR_DEFAULTSIZE);
    Free(wide_exe);
    return icon;
}

static void TrayShowMenu(HWND hwnd)
{
    HMENU menu = CreatePopupMenu();
    if (!menu) return;
    AppendMenuW(menu, MF_STRING | (g_tray_enabled ? MF_CHECKED : 0), IDM_ENABLED, L"Включить второй дисплей");
    AppendMenuW(menu, MF_STRING | (g_tray_enabled ? 0 : MF_CHECKED), IDM_DISABLED, L"Отключить второй дисплей");
    AppendMenuW(menu, MF_SEPARATOR, 0, NULL);
    AppendMenuW(menu, MF_STRING, IDM_QUIT, L"Выход");

    POINT pt;
    GetCursorPos(&pt);
    SetForegroundWindow(hwnd);
    UINT cmd = TrackPopupMenuEx(menu, TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                                pt.x, pt.y, hwnd, NULL);
    DestroyMenu(menu);

    if (cmd == IDM_ENABLED) TraySetCommand(1);
    else if (cmd == IDM_DISABLED) TraySetCommand(2);
    else if (cmd == IDM_QUIT) TraySetCommand(3);
}

static LRESULT CALLBACK TrayWndProc(HWND hwnd, UINT msg, WPARAM wParam, LPARAM lParam)
{
    if (msg == WM_TRAY_CALLBACK) {
        // With NOTIFYICON_VERSION_4 the low word of lParam carries the event and the high word
        // carries the icon id (NOTIFYICONDATAW documentation).
        UINT event = (UINT)(lParam & 0xFFFF);
        if (event == WM_RBUTTONUP || event == WM_CONTEXTMENU_MSG)
            TrayShowMenu(hwnd);
        else if (event == WM_LBUTTONDBLCLK)
            TraySetCommand(g_tray_enabled ? 2 : 1);
        return 0;
    }
    if (msg == WM_COMMAND) {
        UINT id = (UINT)(wParam & 0xFFFF);
        if (id == IDM_ENABLED) TraySetCommand(1);
        else if (id == IDM_DISABLED) TraySetCommand(2);
        else if (id == IDM_QUIT) TraySetCommand(3);
        return 0;
    }
    if (msg == WM_DESTROY) {
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wParam, lParam);
}

// The tray's message loop, run on its own thread.
static DWORD WINAPI TrayThreadProc(LPVOID lpParam)
{
    (void)lpParam;
    HINSTANCE inst = GetModuleHandleW(NULL);
    WNDCLASSEXW wc;
    MemSet(&wc, 0, sizeof(wc));
    wc.cbSize = sizeof(wc);
    wc.lpfnWndProc = TrayWndProc;
    wc.hInstance = inst;
    wc.lpszClassName = TRAY_WNDCLASS_NAME;
    RegisterClassExW(&wc);

    // WS_POPUP: a hidden window without it cannot take the foreground, and the
    // popup menu of the tray closes right after it opens.
    HWND hwnd = CreateWindowExW(0, TRAY_WNDCLASS_NAME, L"SecondDisplay", 0x80000000,
                                0, 0, 0, 0, NULL, NULL, inst, NULL);
    if (!hwnd) {
        "Tray: cannot create the tray window\n";
        return 0;
    }
    g_tray_hwnd = hwnd;
    g_tray_icon = TrayLoadIcon();
    if (!g_tray_icon)
        "Tray: icon file not found - using the default application icon\n";

    NOTIFYICONDATAW data;
    MemSet(&data, 0, sizeof(data));
    data.cbSize = sizeof(data);
    data.hWnd = hwnd;
    data.uID = 1;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = WM_TRAY_CALLBACK;
    data.hIcon = g_tray_icon;
    if (g_tray_enabled)
        wcscpy(data.szTip, L"SecondDisplay: включено (второй дисплей активен)");
    else
        wcscpy(data.szTip, L"SecondDisplay: выключено (второй дисплей отключён)");
    if (!Shell_NotifyIconW(NIM_ADD, &data))
        "Tray: Shell_NotifyIcon(NIM_ADD) failed\n";
    data.uVersion = NOTIFYICON_VERSION_4;
    Shell_NotifyIconW(NIM_SETVERSION, &data);

    MSG msg;
    while (GetMessageW(&msg, NULL, 0, 0) > 0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    return 0;
}
