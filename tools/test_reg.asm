; Mini-repro: find which host step breaks RegisterClassW.
; Exit code: the class atom on success, or 0x80000000 | GetLastError on failure.
; Steps (in the same order the asm host does them before creating the tray thread):
;   1. WSAStartup          (host: main before the watcher)
;   2. CreateProcessA      (host: run_adb_devices / run_hidden spawn adb+pnputil)
;   3. a second thread     (host: watch_tablet_ready)
;   4. RegisterClassW from the tray-like thread

option casemap:none

WSAVER      equ 202h
GENERIC_W   equ 40000000h

EXTERN GetModuleHandleA:PROC
EXTERN GetLastError:PROC
EXTERN RegisterClassW:PROC
EXTERN ExitProcess:PROC
EXTERN CreateThread:PROC
EXTERN WaitForSingleObject:PROC
EXTERN WSAStartup:PROC
EXTERN CreateProcessA:PROC
EXTERN CloseHandle:PROC
EXTERN GetFileAttributesA:PROC
EXTERN EnumDisplayDevicesA:PROC
EXTERN CreateFileA:PROC
EXTERN WriteFile:PROC
EXTERN CreatePipe:PROC
EXTERN SetHandleInformation:PROC
EXTERN ReadFile:PROC
EXTERN socket:PROC
EXTERN connect:PROC
EXTERN select:PROC
EXTERN closesocket:PROC
EXTERN setsockopt:PROC
EXTERN ioctlsocket:PROC

AF_INET     equ 2
SOCK_STREAM equ 1
IPPROTO_TCP equ 6
SOL_SOCKET  equ 0FFFFh
SO_RCVTIMEO equ 1006h
SO_SNDTIMEO equ 1005h
FIONBIO_CMD equ 8004667Eh
HANDLE_FLAG_INHERIT equ 1

GENERIC_WRITE equ 40000000h
FILE_SHARE_READ equ 1
CREATE_ALWAYS   equ 2
INVALID_HANDLE_VALUE equ 0FFFFFFFFFFFFFFFFh

.data
szClass dw 'S','e','c','o','n','d','D','i','s','p','l','a','y','H','o','s','t','T','r','a','y','W','i','n','d','o','w',0
szCmd   db "cmd.exe /c exit", 0
szLog   db "C:\Users\admin\AppData\Local\Temp\opencode\test_reg.log", 0

.data?
align 16
wcBuf   db 80 dup(?)
result  dd ?
wsaBuf  db 512 dup(?)
siBuf   db 104 dup(?)
piBuf   db 24 dup(?)
logH    dq ?
dispDev db 164 dup(?)
dispMon db 164 dup(?)
wrote   dq ?
readH   dq ?
writeH  dq ?
br      dd ?
sock    dq ?
sa4     db 16 dup(?)
fds     db 24 dup(?)
tvs     db 8 dup(?)

.code

dummy proc
    xor     eax, eax
    ret
dummy endp

; Second thread, like the host's readiness watcher: loops without touching window classes.
watcher proc
    mov     ecx, 200
wt_sleep:
    ; Sleep is not imported to keep the test small; just spin briefly.
    loop    wt_sleep
    ret
watcher endp

thread proc
    sub     rsp, 28h
    lea     rdi, wcBuf
    mov     rcx, 10
mz_zero:
    dec     rcx
    mov     qword ptr [rdi+rcx*8], 0
    test    rcx, rcx
    jnz     mz_zero
    lea     rax, dummy
    mov     qword ptr [wcBuf+8], rax
    xor     ecx, ecx
    call    GetModuleHandleA
    mov     qword ptr [wcBuf+24], rax
    lea     rax, szClass
    mov     qword ptr [wcBuf+64], rax

    lea     rcx, wcBuf
    call    RegisterClassW
    test    ax, ax
    jnz     t_ok
    call    GetLastError
    or      eax, 80000000h
    mov     ecx, eax
    jmp     t_exit
t_ok:
    movzx   ecx, ax
t_exit:
    mov     dword ptr [result], ecx
    xor     eax, eax
    add     rsp, 28h
    ret
thread endp

main proc
    sub     rsp, 48h

    ; step 1: WSAStartup, like the host does before anything else
    mov     ecx, WSAVER
    lea     rdx, wsaBuf
    call    WSAStartup

    ; step 1b: the host opens a log file before doing anything else
    lea     rcx, szLog
    mov     edx, GENERIC_WRITE
    mov     r8d, FILE_SHARE_READ
    xor     r9d, r9d
    mov     qword ptr [rsp+20h], CREATE_ALWAYS
    mov     qword ptr [rsp+28h], 80h
    mov     qword ptr [rsp+30h], 0
    call    CreateFileA
    mov     logH, rax

    ; step 1c: the host scans the display topology (detach_vdd_monitors) before
    ; creating the tray thread - EnumDisplayDevicesA only, no display changes here.
    xor     r12d, r12d
ed_loop:
    cmp     r12d, 16
    jae     ed_done
    lea     rcx, dispDev
    mov     r8, 164
ed_zero:
    dec     r8
    mov     byte ptr [rcx+r8], 0
    test    r8, r8
    jnz     ed_zero
    mov     dword ptr [dispDev], 164
    xor     ecx, ecx
    mov     edx, r12d
    lea     r8, dispDev
    xor     r9d, r9d
    call    EnumDisplayDevicesA
    test    eax, eax
    jz      ed_next
    lea     rcx, dispDev+4
    xor     edx, edx
    lea     r8, dispMon
    xor     r9d, r9d
    mov     dword ptr [dispMon], 164
    call    EnumDisplayDevicesA
ed_next:
    inc     r12d
    jmp     ed_loop
ed_done:

    ; step 2: CreateProcessA over a pipe, like run_adb_cmd/run_adb_devices
    lea     rcx, readH
    lea     rdx, writeH
    xor     r8d, r8d
    xor     r9d, r9d
    call    CreatePipe
    mov     rcx, writeH
    mov     edx, HANDLE_FLAG_INHERIT
    xor     r8d, r8d
    call    SetHandleInformation
    lea     rcx, siBuf
    mov     r8, 104
sp_zero:
    dec     r8
    mov     byte ptr [rcx+r8], 0
    test    r8, r8
    jnz     sp_zero
    mov     dword ptr [siBuf], 104
    mov     dword ptr [siBuf+60], 101h          ; STARTF_USESTDHANDLES|USESHOWWINDOW
    mov     rax, readH
    mov     qword ptr [siBuf+80], rax           ; hStdInput
    mov     rax, writeH
    mov     qword ptr [siBuf+88], rax           ; hStdOutput
    mov     qword ptr [siBuf+96], rax           ; hStdError
    xor     ecx, ecx
    lea     rdx, szCmd
    xor     r8d, r8d
    xor     r9d, r9d
    mov     qword ptr [rsp+20h], 1              ; inherit
    mov     qword ptr [rsp+28h], 08000000h      ; CREATE_NO_WINDOW
    mov     qword ptr [rsp+30h], 0
    mov     qword ptr [rsp+38h], 0
    lea     rax, siBuf
    mov     [rsp+40h], rax
    lea     rax, piBuf
    mov     [rsp+48h], rax
    call    CreateProcessA
    ; drain the pipe like run_adb_cmd does
    lea     rcx, readH
    lea     rdx, dispDev
    mov     r8d, 160
    lea     r9, br
    mov     qword ptr [rsp+20h], 0
    call    ReadFile
    test    eax, eax
    jz      m_skip_close
    lea     rcx, piBuf
    mov     edx, dword ptr [piBuf]
    call    CloseHandle
    lea     rcx, piBuf
    mov     edx, dword ptr [piBuf+8]
    call    CloseHandle
m_skip_close:
    mov     rcx, readH
    call    CloseHandle
    mov     rcx, writeH
    call    CloseHandle

    ; step 2b: an adb-link style socket round-trip (connect to the local adb server,
    ; or any listener; a refused connection exercises the same syscall path)
    mov     ecx, AF_INET
    mov     edx, SOCK_STREAM
    mov     r8d, IPPROTO_TCP
    call    socket
    mov     sock, rax
    cmp     eax, -1
    je      m_no_sock
    mov     dword ptr [sa4], AF_INET
    mov     word ptr [sa4+2], 0B911h             ; htons(4609)
    mov     dword ptr [sa4+4], 0100007Fh        ; 127.0.0.1
    mov     rcx, qword ptr [sock]
    lea     rdx, sa4
    mov     r8d, 16
    call    connect
    ; non-blocking mode like adb_link does
    mov     rcx, qword ptr [sock]
    mov     edx, FIONBIO_CMD
    lea     r8, br
    call    ioctlsocket
    mov     rcx, qword ptr [sock]
    call    closesocket
m_no_sock:

    ; step 3: a second thread, like the host's watcher
    xor     ecx, ecx
    xor     edx, edx
    lea     r8, watcher
    xor     r9d, r9d
    mov     qword ptr [rsp+20h], 0
    mov     qword ptr [rsp+28h], 0
    call    CreateThread
    test    rax, rax
    jz      m_thread
    mov     rcx, rax
    mov     edx, 1000
    call    WaitForSingleObject

    ; step 4: the tray-like thread that registers the class
m_thread:
    xor     ecx, ecx
    xor     edx, edx
    lea     r8, thread
    xor     r9d, r9d
    mov     qword ptr [rsp+20h], 0
    mov     qword ptr [rsp+28h], 0
    call    CreateThread
    mov     rcx, rax
    mov     edx, 0FFFFFFFFh
    call    WaitForSingleObject
    mov     ecx, dword ptr [result]
    call    ExitProcess
main endp
end
