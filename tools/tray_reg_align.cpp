// Does RegisterClassW reject a misaligned (odd-address) class name?
//
// The asm host fails with ERROR_INVALID_ACCESS (998) while the same code in a standalone
// program works. The only difference found so far: in the host the UTF-16 class name sits
// at an odd address (the .data section has an odd number of bytes before it), while in
// the standalone program it is word-aligned.
//
// This probe registers the same class twice: once from a word-aligned buffer and once
// from a buffer shifted by one byte. If only the shifted one fails with 998, that is the
// cause.
//
// Build: cl /EHsc tray_reg_align.cpp user32.lib

#include <windows.h>
#include <cstdio>

static LRESULT CALLBACK dummy_proc(HWND, UINT, WPARAM, LPARAM) { return 0; }

static const wchar_t* kName = L"SecondDisplayHostTrayWindow";

static bool register_at(const wchar_t* name, DWORD& err) {
    WNDCLASSW wc{};
    wc.lpfnWndProc = dummy_proc;
    wc.hInstance = GetModuleHandleW(nullptr);
    wc.lpszClassName = name;
    SetLastError(0);
    ATOM a = RegisterClassW(&wc);
    if (a != 0) {
        UnregisterClassW(name, wc.hInstance);
        err = 0;
        return true;
    }
    err = GetLastError();
    return false;
}

int main() {
    // an aligned buffer
    static wchar_t aligned[64];
    // a buffer shifted by one byte: the wide string starts at an odd address
    static unsigned char shifted[128];

    for (int i = 0; i < 64; i++) aligned[i] = kName[i];
    unsigned char* raw = shifted + 1;   // an odd address
    wchar_t* misaligned = (wchar_t*)raw;
    for (int i = 0; i < 64; i++) misaligned[i] = kName[i];

    printf("aligned   buffer address=%p (even=%d)\n", (void*)aligned, ((uintptr_t)aligned % 2) == 0);
    printf("shifted   buffer address=%p (even=%d)\n", (void*)misaligned, ((uintptr_t)misaligned % 2) == 0);

    DWORD err = 0;
    if (register_at(aligned, err))
        printf("RegisterClassW (aligned)   OK\n");
    else
        printf("RegisterClassW (aligned)   FAIL err=%lu\n", err);

    if (register_at(misaligned, err))
        printf("RegisterClassW (misaligned) OK\n");
    else
        printf("RegisterClassW (misaligned) FAIL err=%lu%s\n", err,
               err == 998 ? "  <- ERROR_INVALID_ACCESS" : "");

    return 0;
}
