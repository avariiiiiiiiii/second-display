; Faithful repro of the asm host's tray class registration.
;
; The host's RegisterClassW fails with ERROR_INVALID_ACCESS (998) in the main thread and in
; the tray thread, while a reduced standalone test (tools/test_reg.asm) registers fine.
; This program copies the host's registration block verbatim - the same WNDCLASS in .data,
; the same wide class name, the same instruction order - so the difference between "works"
; and "fails" can be pinned down.
;
; Exit code: 0 = the class registered, otherwise 0x80000000 | GetLastError().

option casemap:none

EXTERN GetModuleHandleA:PROC
EXTERN GetLastError:PROC
EXTERN RegisterClassW:PROC
EXTERN UnregisterClassW:PROC
EXTERN ExitProcess:PROC
EXTERN GetStdHandle:PROC
EXTERN WriteFile:PROC

STD_OUTPUT_HANDLE equ -11

.data
; the same name the host uses (tray_strings.inc): the host's own string is cut short,
; so the class is called "SecondDisplayHostTrayWind" in reality
szTrayClassW dw 0053h, 0065h, 0063h, 006Fh, 006Eh, 0064h, 0044h, 0069h, 0073h, 0070h, 006Ch, 0061h
    dw 0079h, 0048h, 006Fh, 0073h, 0074h, 0052h, 0061h, 0079h, 0057h, 0069h, 006Eh
    dw 0064h, 006Fh, 0077h, 0000h

align 16
trayWndClass  dq 10 dup(?)          ; WNDCLASSEXW (80 bytes, dq forces 8-byte alignment)

.data?
outH    dq ?
outWrote dq ?

.code

; The window procedure: a plain MASM proc, exactly like the host's tray_wnd_proc stub.
tray_wnd_proc proc
    xor     eax, eax
    ret
tray_wnd_proc endp

cout proc
    push    rbx
    sub     rsp, 20h
    mov     ebx, edx
    mov     r10, rcx
    mov     rcx, outH
    mov     rdx, r10
    mov     r8d, ebx
    lea     r9, outWrote
    mov     qword ptr [rsp+20h], 0
    call    WriteFile
    add     rsp, 20h
    pop     rbx
    ret
cout endp

main proc
    sub     rsp, 38h

    mov     ecx, STD_OUTPUT_HANDLE
    call    GetStdHandle
    mov     outH, rax

    ; ---- the host's main-thread registration block, verbatim ----
    lea     rdi, trayWndClass
    mov     rcx, 10
tmd_zero:
    dec     rcx
    mov     qword ptr [rdi+rcx*8], 0
    test    rcx, rcx
    jnz     tmd_zero
    lea     rax, tray_wnd_proc
    mov     qword ptr [trayWndClass+8], rax    ; lpfnWndProc
    xor     ecx, ecx
    call    GetModuleHandleA
    mov     qword ptr [trayWndClass+24], rax   ; hInstance
    lea     rax, szTrayClassW
    mov     qword ptr [trayWndClass+64], rax   ; lpszClassName
    lea     rcx, trayWndClass
    call    RegisterClassW
    test    ax, ax
    jnz     twc_main_ok
    call    GetLastError
    or      eax, 80000000h
    mov     ecx, eax
    jmp     main_exit
twc_main_ok:
    xor     ecx, ecx
    ; unregister again so the next run starts from the same state
    push    rax
    xor     ecx, ecx
    call    GetModuleHandleA
    mov     rdx, rax
    lea     rcx, szTrayClassW
    call    UnregisterClassW
    pop     rax
    xor     ecx, ecx
main_exit:
    call    ExitProcess
main endp
end

