// Step-by-step probe: which of the asm host's startup steps breaks RegisterClassW?
//
// RegisterClassW fails with ERROR_INVALID_ACCESS (998) in the asm host, both in the main
// thread and in the tray thread. The C++ probe registers the class fine, so the trigger is
// one of the host's startup steps. This program replays them one by one and tries to
// register the class after each one.
//
// The class is unregistered after every attempt, so a later attempt cannot fail with
// ERROR_CLASS_ALREADY_EXISTS.
//
// Build: cl /EHsc tray_reg_steps.cpp user32.lib advapi32.lib

#include <windows.h>
#include <cstdio>
#include <string>
#include <cstdarg>

static const wchar_t* kClassName = L"SecondDisplayHostTrayWindow";
static HANDLE g_log = nullptr;
static DWORD g_step = 0;

static void plog(const char* fmt, ...);

static LRESULT CALLBACK dummy_proc(HWND, UINT, WPARAM, LPARAM) { return 0; }

static DWORD WINAPI dummy_thread(LPVOID) { return 0; }

static DWORD WINAPI register_on_thread(LPVOID) {
    WNDCLASSW wc{};
    wc.lpfnWndProc = dummy_proc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = kClassName;
    SetLastError(0);
    ATOM a = RegisterClassW(&wc);
    DWORD err = GetLastError();
    if (a) {
        UnregisterClassW(kClassName, wc.hInstance);
        plog("thread registration OK atom=%u\n", (unsigned)a);
    } else {
        plog("thread registration FAIL err=%lu\n", err);
    }
    return 0;
}

static void plog(const char* fmt, ...) {
    char buf[512];
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(buf, sizeof(buf), fmt, ap);
    va_end(ap);
    if (n < 0) return;
    if (g_log) {
        DWORD written = 0;
        WriteFile(g_log, buf, (DWORD)n, &written, nullptr);
    }
    printf("%s", buf);
    fflush(stdout);
}

// Register the class and report. Returns true on success.
static bool try_register(const char* where) {
    WNDCLASSW wc{};
    wc.lpfnWndProc = dummy_proc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = kClassName;
    SetLastError(0);
    ATOM a = RegisterClassW(&wc);
    DWORD err = GetLastError();
    if (a != 0) {
        UnregisterClassW(kClassName, wc.hInstance);
        plog("step %-2lu %-28s OK   atom=%u\n", g_step, where, (unsigned)a);
        return true;
    }
    plog("step %-2lu %-28s FAIL err=%lu\n", g_step, where, err);
    return false;
}

static void check(const char* where) {
    g_step++;
    try_register(where);
    if (g_step > 0 && g_step == 1) {
        // nothing special
    }
}

int main() {
    g_step = 0;
    plog("pid=%lu\n", GetCurrentProcessId());
    try_register("start");

    // ---- step 1: the log file (the host opens it before anything else) ----
    char env[MAX_PATH] = {};
    DWORD envLen = GetEnvironmentVariableA("LOCALAPPDATA", env, MAX_PATH);
    if (envLen) {
        strcat_s(env, "\\SecondDisplaySteps");
        CreateDirectoryA(env, nullptr);
        strcat_s(env, "\\steps.log");
        g_log = CreateFileA(env, GENERIC_WRITE, FILE_SHARE_READ, nullptr, CREATE_ALWAYS,
                            FILE_ATTRIBUTE_NORMAL, nullptr);
    }
    SYSTEMTIME st;
    GetLocalTime(&st);
    plog("step %-2lu %-28s (log opened)\n", g_step, "env+log");

    // ---- step 2: WSAStartup ----
    WSADATA wsa;
    WSAStartup(0x202, &wsa);
    check("after WSAStartup");

    // ---- step 3: the display scan (EnumDisplayDevicesA over 16 slots) ----
    for (int i = 0; i < 16; i++) {
        DISPLAY_DEVICEA dd{};
        dd.cb = sizeof(dd);
        if (!EnumDisplayDevicesA(nullptr, (DWORD)i, &dd, 0)) continue;
        DISPLAY_DEVICEA dm{};
        dm.cb = sizeof(dm);
        EnumDisplayDevicesA(dd.DeviceName, 0, &dm, 0);
    }
    check("after display scan");

    // ---- step 4: a hidden child process over a pipe (run_adb_cmd) ----
    {
        SECURITY_ATTRIBUTES sa{};
        sa.nLength = sizeof(sa);
        sa.bInheritHandle = TRUE;
        HANDLE readH = nullptr, writeH = nullptr;
        CreatePipe(&readH, &writeH, &sa, 0);
        SetHandleInformation(writeH, HANDLE_FLAG_INHERIT, 0);
        SetHandleInformation(readH, HANDLE_FLAG_INHERIT, 0);

        STARTUPINFOA si{};
        si.cb = sizeof(si);
        si.dwFlags = STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW;
        si.wShowWindow = SW_HIDE;
        si.hStdInput = readH;
        si.hStdOutput = writeH;
        si.hStdError = writeH;
        PROCESS_INFORMATION pi{};
        char cmd[] = "cmd.exe /c exit";
        if (CreateProcessA(nullptr, cmd, nullptr, nullptr, TRUE, CREATE_NO_WINDOW, nullptr,
                           nullptr, &si, &pi)) {
            WaitForSingleObject(pi.hProcess, 2000);
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
        char buf[256];
        DWORD got = 0;
        // Close the write end first, otherwise ReadFile waits for an EOF that never comes.
        CloseHandle(writeH);
        ReadFile(readH, buf, sizeof(buf), &got, nullptr);
        CloseHandle(readH);
    }
    check("after hidden child process");

    // ---- step 5: a socket round-trip (adb_link_connect) ----
    {
        SOCKET s = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
        sockaddr_in a{};
        a.sin_family = AF_INET;
        a.sin_port = htons(4609);
        a.sin_addr.S_un.S_addr = htonl(0x7F000001);
        connect(s, (sockaddr*)&a, sizeof(a));
        u_long on = 1;
        ioctlsocket(s, FIONBIO, &on);
        closesocket(s);
    }
    check("after socket round-trip");

    // ---- step 6: a second thread ----
    {
        HANDLE t = CreateThread(nullptr, 0, dummy_thread, nullptr, 0, nullptr);
        if (t) {
            WaitForSingleObject(t, 1000);
            CloseHandle(t);
        }
    }
    check("after second thread");

    // ---- step 7: a window class registered on a separate thread ----
    {
        HANDLE t = CreateThread(nullptr, 0, register_on_thread, nullptr, 0, nullptr);
        if (t) {
            WaitForSingleObject(t, 5000);
            CloseHandle(t);
        }
    }

    // ---- step 8: OpenDesktop + SetThreadDesktop (the capture does this) ----
    {
        HDESK d = OpenDesktopA("Default", 0, FALSE, 0x01FF);
        if (d) {
            BOOL ok = SetThreadDesktop(d);
            plog("SetThreadDesktop(Default) -> %d err=%lu\n", ok, GetLastError());
        } else {
            plog("OpenDesktopA(Default) failed err=%lu\n", GetLastError());
        }
    }
    check("after SetThreadDesktop");

    plog("done\n");
    return 0;
}
