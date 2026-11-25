// Tray registration probe: why does the asm host's RegisterClassW fail with ERROR_INVALID_ACCESS?
//
// The asm host registers its tray window class in the main thread and gets 998
// (ERROR_INVALID_ACCESS). The Rust host registers the same class successfully with
// RegisterClassExW. This probe runs the same registrations from C++ so the environment
// and the API variants can be compared without the hand-written assembly.
//
// Build (console):  cl /EHsc tray_reg_probe.cpp user32.lib
// Build (GUI, manual entry, like the asm host):
//   cl /EHsc /GS- /c tray_reg_probe.cpp && link /SUBSYSTEM:WINDOWS /ENTRY:mainCRTStartup ...

#include <windows.h>
#include <cstdio>

static const wchar_t* kClassName = L"SecondDisplayHostTrayWindow";

static LRESULT CALLBACK dummy_proc(HWND, UINT, WPARAM, LPARAM) { return 0; }

static void report(const char* what, ATOM atom, DWORD err) {
    if (atom != 0) {
        printf("%-28s OK   atom=%u\n", what, (unsigned)atom);
    } else {
        printf("%-28s FAIL err=%lu\n", what, err);
    }
    fflush(stdout);
}

static ATOM try_class_w() {
    WNDCLASSW wc{};
    wc.lpfnWndProc = dummy_proc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = kClassName;
    SetLastError(0);
    ATOM a = RegisterClassW(&wc);
    if (a == 0) printf("  [class_w] GetLastError=%lu\n", GetLastError());
    else UnregisterClassW(kClassName, wc.hInstance);
    return a;
}

static ATOM try_class_ex_w() {
    WNDCLASSEXW wc{};
    wc.cbSize = sizeof(wc);
    wc.lpfnWndProc = dummy_proc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = kClassName;
    SetLastError(0);
    ATOM a = RegisterClassExW(&wc);
    if (a == 0) printf("  [class_ex_w] GetLastError=%lu\n", GetLastError());
    else UnregisterClassW(kClassName, wc.hInstance);
    return a;
}

static void report_desktop() {
    // Which window station / desktop is this thread on?
    HDESK desk = GetThreadDesktop(GetCurrentThreadId());
    wchar_t name[256];
    name[0] = 0;
    if (desk) {
        DWORD need = 0;
        GetUserObjectInformationW(desk, UOI_NAME, name, sizeof(name), &need);
    }
    printf("desktop: %ls (handle=%p)\n", name[0] ? name : L"?", (void*)desk);

    HWINSTA sta = GetProcessWindowStation();
    wchar_t sname[256];
    sname[0] = 0;
    if (sta) {
        DWORD need = 0;
        GetUserObjectInformationW(sta, UOI_NAME, sname, sizeof(sname), &need);
    }
    printf("window station: %ls (handle=%p)\n", sname[0] ? sname : L"?", (void*)sta);
    fflush(stdout);
}

int main() {
    printf("pid=%lu\n", GetCurrentProcessId());
    report_desktop();

    SetLastError(0);
    ATOM a = try_class_w();
    report("RegisterClassW", a, GetLastError());

    SetLastError(0);
    ATOM b = try_class_ex_w();
    report("RegisterClassExW", b, GetLastError());

    // A second attempt right after the first, without unregistering, to see whether the
    // failure is "the class already exists" in disguise.
    WNDCLASSW wc{};
    wc.lpfnWndProc = dummy_proc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = kClassName;
    SetLastError(0);
    ATOM c = RegisterClassW(&wc);
    report("RegisterClassW (2nd)", c, GetLastError());
    if (c) UnregisterClassW(kClassName, wc.hInstance);

    // Create the window after a successful registration.
    SetLastError(0);
    HWND hwnd = CreateWindowExW(0, kClassName, L"probe", WS_POPUP, 0, 0, 0, 0,
                                nullptr, nullptr, GetModuleHandleW(nullptr), nullptr);
    printf("CreateWindowExW: hwnd=%p err=%lu\n", (void*)hwnd, GetLastError());
    if (hwnd) DestroyWindow(hwnd);

    return 0;
}
