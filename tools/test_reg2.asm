; Mini-repro #2: the host's exact startup sequence before RegisterClassW.
; The host's tray registration fails with ERROR_NOACCESS even in its main thread,
; while every reduced repro succeeds - so this repro replays the exact pre-registration
; steps of host-asm/main.asm: env var, log dir, log file, timestamped header, WSAStartup,
; a spawned process, a pipe, a socket round-trip, a display scan, a second thread.

option casemap:none

WSAVER      equ 202h
GENERIC_W   equ 40000000h
FILE_SHARE_READ equ 1
CREATE_ALWAYS   equ 2
FILE_ATTRIBUTE_NORMAL equ 80h
INVALID_HANDLE_VALUE equ 0FFFFFFFFFFFFFFFFh

EXTERN GetModuleHandleA:PROC
EXTERN GetLastError:PROC
EXTERN RegisterClassW:PROC
EXTERN ExitProcess:PROC
EXTERN CreateThread:PROC
EXTERN WaitForSingleObject:PROC
EXTERN WSAStartup:PROC
EXTERN CreateProcessA:PROC
EXTERN CloseHandle:PROC
EXTERN GetEnvironmentVariableA:PROC
EXTERN CreateDirectoryA:PROC
EXTERN CreateFileA:PROC
EXTERN WriteFile:PROC
EXTERN GetLocalTime:PROC
EXTERN GetModuleFileNameA:PROC
EXTERN GetFileAttributesA:PROC
EXTERN CreatePipe:PROC
EXTERN SetHandleInformation:PROC
EXTERN ReadFile:PROC
EXTERN EnumDisplayDevicesA:PROC
EXTERN socket:PROC
EXTERN connect:PROC
EXTERN closesocket:PROC
EXTERN ioctlsocket:PROC

.data
szClass dw 'S','e','c','o','n','d','D','i','s','p','l','a','y','H','o','s','t','T','r','a','y','W','i','n','d','o','w',0
szCmd   db "cmd.exe /c exit", 0
szEnv   db "LOCALAPPDATA", 0
szSub   db "\SecondDisplayMini", 0
szTail  db "\mini.log", 0
szHead  db "] mini", 13, 10, 0
szBare  db "nonexistent.exe", 0

.data?
align 16
wcBuf   db 80 dup(?)
result  dd ?
wsaBuf  db 512 dup(?)
siBuf   db 104 dup(?)
piBuf   db 24 dup(?)
logH    dq ?
envBuf  db 520 dup(?)
lineBuf db 128 dup(?)
stdTime db 16 dup(?)
dispDev db 164 dup(?)
dispMon db 164 dup(?)
wrote   dq ?
readH   dq ?
writeH  dq ?
br      dd ?
sock    dq ?
sa4     db 16 dup(?)
modBuf  db 520 dup(?)

.code

; Copy a NUL-terminated string. rcx = dest, rdx = src. Returns rax = dest end.
copy_z proc
    mov     rax, rcx
cz_loop:
    mov     r8b, byte ptr [rdx]
    mov     byte ptr [rax], r8b
    test    r8b, r8b
    jz      cz_done
    inc     rax
    inc     rdx
    jmp     cz_loop
cz_done:
    ret
copy_z endp

; Two decimal digits into [rcx]. edx = value.
u2 proc
    mov     eax, edx
    xor     edx, edx
    mov     r8, 10
    div     r8
    add     al, '0'
    add     dl, '0'
    mov     byte ptr [rcx], al
    mov     byte ptr [rcx+1], dl
    ret
u2 endp

; emit: WriteFile into the log. rcx = data, edx = length.
emit proc
    push    rbx
    sub     rsp, 20h
    mov     ebx, edx          ; length
    mov     r10, rcx          ; data
    mov     rcx, logH
    mov     rdx, r10
    mov     r8d, ebx
    lea     r9, wrote
    mov     qword ptr [rsp+20h], 0
    call    WriteFile
    add     rsp, 20h
    pop     rbx
    ret
emit endp

emit_z proc
    mov     rax, rcx
emz_len:
    cmp     byte ptr [rax], 0
    je      emz_call
    inc     rax
    jmp     emz_len
emz_call:
    sub     rax, rcx
    mov     edx, eax
    call    emit
    ret
emit_z endp

dummy proc
    xor     eax, eax
    ret
dummy endp

watcher proc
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
    sub     rsp, 38h

    ; ---- env: LOCALAPPDATA ----
    lea     rcx, szEnv
    lea     rdx, envBuf
    mov     r8d, 520
    call    GetEnvironmentVariableA

    ; ---- dir = %LOCALAPPDATA% + "\SecondDisplayMini" ----
    lea     rcx, envBuf
    add     rcx, rax
    lea     rdx, szSub
    call    copy_z

    ; ---- resolve module path (host: resolve_adb_path) ----
    xor     ecx, ecx
    lea     rdx, modBuf
    mov     r8d, 520
    call    GetModuleFileNameA
    lea     rcx, modBuf
    xor     edx, edx
    dec     edx
    call    GetFileAttributesA

    ; ---- create dir, open log ----
    lea     rcx, envBuf
    xor     edx, edx
    call    CreateDirectoryA
    lea     rcx, envBuf
    lea     rdx, szTail
    call    copy_z
    lea     rcx, envBuf
    mov     edx, GENERIC_W
    mov     r8d, FILE_SHARE_READ
    xor     r9d, r9d
    mov     qword ptr [rsp+20h], CREATE_ALWAYS
    mov     qword ptr [rsp+28h], FILE_ATTRIBUTE_NORMAL
    mov     qword ptr [rsp+30h], 0
    call    CreateFileA
    mov     logH, rax

    ; ---- header: "[HH:MM:SS] mini" written to the log ----
    lea     rcx, stdTime
    call    GetLocalTime
    lea     rcx, lineBuf
    mov     byte ptr [rcx], '['
    lea     rcx, lineBuf+1
    movzx   edx, word ptr [stdTime+8]
    call    u2
    lea     rcx, lineBuf
    lea     rdx, szHead
    call    copy_z
    lea     rcx, lineBuf
    mov     edx, 8
    call    emit

    ; ---- WSAStartup ----
    mov     ecx, WSAVER
    lea     rdx, wsaBuf
    call    WSAStartup

    ; ---- display scan (host: detach_vdd_monitors) ----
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

    ; ---- spawn a hidden process over a pipe (host: run_adb_cmd) ----
    lea     rcx, readH
    lea     rdx, writeH
    xor     r8d, r8d
    xor     r9d, r9d
    call    CreatePipe
    mov     rcx, writeH
    mov     edx, 1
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
    mov     dword ptr [siBuf+60], 101h
    mov     rax, readH
    mov     qword ptr [siBuf+80], rax
    mov     rax, writeH
    mov     qword ptr [siBuf+88], rax
    mov     qword ptr [siBuf+96], rax
    xor     ecx, ecx
    lea     rdx, szCmd
    xor     r8d, r8d
    xor     r9d, r9d
    mov     qword ptr [rsp+20h], 1
    mov     qword ptr [rsp+28h], 08000000h
    mov     qword ptr [rsp+30h], 0
    mov     qword ptr [rsp+38h], 0
    lea     rax, siBuf
    mov     [rsp+40h], rax
    lea     rax, piBuf
    mov     [rsp+48h], rax
    call    CreateProcessA
    lea     rcx, readH
    lea     rdx, dispDev
    mov     r8d, 160
    lea     r9, br
    mov     qword ptr [rsp+20h], 0
    call    ReadFile
    lea     rcx, piBuf
    mov     edx, dword ptr [piBuf]
    call    CloseHandle
    lea     rcx, piBuf
    mov     edx, dword ptr [piBuf+8]
    call    CloseHandle
    mov     rcx, readH
    call    CloseHandle
    mov     rcx, writeH
    call    CloseHandle

    ; ---- a socket round-trip (host: adb_link_connect) ----
    mov     ecx, 2
    mov     edx, 1
    mov     r8d, 6
    call    socket
    mov     sock, rax
    mov     dword ptr [sa4], 2
    mov     word ptr [sa4+2], 0B911h
    mov     dword ptr [sa4+4], 0100007Fh
    mov     rcx, qword ptr [sock]
    lea     rdx, sa4
    mov     r8d, 16
    call    connect
    mov     rcx, qword ptr [sock]
    mov     edx, 08004667Eh
    lea     r8, br
    call    ioctlsocket
    mov     rcx, qword ptr [sock]
    call    closesocket

    ; ---- a second thread (host: watcher) ----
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

    ; ---- the tray-like thread ----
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
