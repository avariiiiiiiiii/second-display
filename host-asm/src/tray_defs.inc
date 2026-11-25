; SecondDisplay host (asm) - system tray icon.
;
; The tray lets the user switch the host on/off and quit it without killing the process from
; the task manager. Built directly on the shell API (Shell_NotifyIconW + a hidden message
; window), the same way the C# host does it, so the tray behaves identically in every host
; implementation (C#, Rust, native Rust, asm, HolyC, Zig).
;
; The window procedure is a plain MASM proc (no captured state), so the command it produces is
; written into a global the main loop polls.

WM_TRAY_CALLBACK   equ 08001h        ; WM_APP + 1
WM_CONTEXTMENU     equ 007Bh
WM_LBUTTONDBLCLK   equ 0203h
WM_RBUTTONUP       equ 0205h
WM_DESTROY_MSG     equ 0002h
WM_COMMAND_MSG     equ 0111h

IDM_ENABLED        equ 1001
IDM_DISABLED       equ 1002
IDM_QUIT           equ 1003

TRAY_CMD_NONE      equ 0
TRAY_CMD_ENABLE    equ 1
TRAY_CMD_DISABLE   equ 2
TRAY_CMD_QUIT      equ 3

NIM_ADD            equ 0
NIM_MODIFY         equ 1
NIM_DELETE         equ 2
NIM_SETVERSION     equ 4
NIF_MESSAGE        equ 1
NIF_ICON           equ 2
NIF_TIP            equ 4
NOTIFYICON_VERSION_4 equ 4

MF_STRING          equ 0
MF_SEPARATOR       equ 0800h
MF_CHECKED         equ 8
TPM_RIGHTBUTTON    equ 2
TPM_RETURNCMD      equ 100h
TPM_NONOTIFY       equ 80h
IMAGE_ICON_TYPE    equ 1
LR_LOADFROMFILE    equ 10h
LR_DEFAULTSIZE     equ 40h
