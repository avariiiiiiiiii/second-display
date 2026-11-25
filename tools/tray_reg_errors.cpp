// Which broken argument makes RegisterClassW fail with ERROR_INVALID_ACCESS (998)?
//
// The asm host's tray registration fails with 998 for every variant: the plain
// RegisterClassW, another class name, RegisterClassExW with a filled cbSize and
// hInstance = 0. A C++ program with the same code registers fine, so the trigger is
// something about the call or the environment. This probe breaks the arguments one at
// a time and prints the error code for each case.
//
// Build: cl /EHsc tray_reg_errors.cpp user32.lib

#include <windows.h>
#include <cstdio>

static const wchar_t* kClassName = L"SecondDisplayHostTrayWindow";

static LRESULT CALLBACK dummy_proc(HWND, UINT, WPARAM, LPARAM) { return 0; }

static void show(const char* what, DWORD err) {
    printf("%-42s err=%lu%s\n", what, err, err == 998 ? "  <- ERROR_INVALID_ACCESS" : "");
    fflush(stdout);
}

static void fill(WNDCLASSW& wc, HINSTANCE inst, const wchar_t* name, WNDPROC proc) {
    ZeroMemory(&wc, sizeof(wc));
    wc.lpfnWndProc = proc;
    wc.hInstance = inst;
    wc.lpszClassName = name;
}

int main() {
    HMODULE self = GetModuleHandleW(nullptr);
    printf("self=%p\n", (void*)self);

    // 1: the plain, correct call
    {
        WNDCLASSW wc;
        fill(wc, self, kClassName, dummy_proc);
        SetLastError(0);
        ATOM a = RegisterClassW(&wc);
        DWORD e = a ? 0 : GetLastError();
        show("plain RegisterClassW", e);
        if (a) UnregisterClassW(kClassName, self);
    }

    // 2: hInstance = 0
    {
        WNDCLASSW wc;
        fill(wc, nullptr, kClassName, dummy_proc);
        SetLastError(0);
        ATOM a = RegisterClassW(&wc);
        DWORD e = a ? 0 : GetLastError();
        show("hInstance = NULL", e);
        if (a) UnregisterClassW(kClassName, self);
    }

    // 3: a garbage hInstance
    {
        WNDCLASSW wc;
        fill(wc, (HINSTANCE)0x12345678, kClassName, dummy_proc);
        SetLastError(0);
        ATOM a = RegisterClassW(&wc);
        DWORD e = a ? 0 : GetLastError();
        show("hInstance = 0x12345678", e);
    }

    // 4: a garbage wndproc
    {
        WNDCLASSW wc;
        fill(wc, self, kClassName, (WNDPROC)0x12345678);
        SetLastError(0);
        ATOM a = RegisterClassW(&wc);
        DWORD e = a ? 0 : GetLastError();
        show("lpfnWndProc = 0x12345678", e);
    }

    // 5: a garbage class name pointer
    {
        WNDCLASSW wc;
        fill(wc, self, (const wchar_t*)0x12345678, dummy_proc);
        SetLastError(0);
        ATOM a = RegisterClassW(&wc);
        DWORD e = a ? 0 : GetLastError();
        show("lpszClassName = 0x12345678", e);
    }

    // 6: RegisterClassExW with cbSize = 0
    {
        WNDCLASSEXW wc;
        ZeroMemory(&wc, sizeof(wc));
        wc.lpfnWndProc = dummy_proc;
        wc.hInstance = self;
        wc.lpszClassName = kClassName;
        SetLastError(0);
        ATOM a = RegisterClassExW(&wc);
        DWORD e = a ? 0 : GetLastError();
        show("RegisterClassExW cbSize = 0", e);
        if (a) UnregisterClassW(kClassName, self);
    }

    // 7: RegisterClassExW with the right cbSize
    {
        WNDCLASSEXW wc;
        ZeroMemory(&wc, sizeof(wc));
        wc.cbSize = sizeof(wc);
        wc.lpfnWndProc = dummy_proc;
        wc.hInstance = self;
        wc.lpszClassName = kClassName;
        SetLastError(0);
        ATOM a = RegisterClassExW(&wc);
        DWORD e = a ? 0 : GetLastError();
        show("RegisterClassExW cbSize = 80", e);
        if (a) UnregisterClassW(kClassName, self);
    }

    // 8: the same call from a thread
    {
        HANDLE t = CreateThread(nullptr, 0, [](LPVOID) -> DWORD {
            WNDCLASSW wc;
            fill(wc, GetModuleHandleW(nullptr), kClassName, dummy_proc);
            SetLastError(0);
            ATOM a = RegisterClassW(&wc);
            DWORD e = a ? 0 : GetLastError();
            printf("%-42s err=%lu\n", "RegisterClassW on a thread", e);
            if (a) UnregisterClassW(kClassName, GetModuleHandleW(nullptr));
            fflush(stdout);
            return 0;
        }, nullptr, 0, nullptr);
        if (t) { WaitForSingleObject(t, 5000); CloseHandle(t); }
    }

    // 9: after switching the thread to the "Default" desktop explicitly
    {
        HDESK d = OpenDesktopW(L"Default", 0, FALSE, 0x01FF);
        printf("OpenDesktopW(Default) -> %p err=%lu\n", (void*)d, GetLastError());
        if (d) {
            BOOL ok = SetThreadDesktop(d);
            printf("SetThreadDesktop -> %d err=%lu\n", ok, GetLastError());
        }
        WNDCLASSW wc;
        fill(wc, self, kClassName, dummy_proc);
        SetLastError(0);
        ATOM a = RegisterClassW(&wc);
        DWORD e = a ? 0 : GetLastError();
        show("RegisterClassW after SetThreadDesktop", e);
        if (a) UnregisterClassW(kClassName, self);
    }

    return 0;
}
