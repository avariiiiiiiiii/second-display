//! System-tray icon: switch the host on/off and quit it without killing the process.
//!
//! Built directly on the shell API (`Shell_NotifyIconW` + a hidden message window), the same way
//! the C# host does it, so the tray behaves identically in every host implementation
//! (C#, Rust, native Rust, asm, HolyC, Zig). This variant talks to the Win32 API through the
//! project's own FFI layer (`crate::win`) - no external crates.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

use crate::win::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, LoadImageW, PostQuitMessage,
    RegisterClassExW, SetForegroundWindow, Shell_NotifyIconW, TrackPopupMenuEx, TranslateMessage,
    IMAGE_ICON, LR_DEFAULTSIZE, LR_LOADFROMFILE, MF_CHECKED, MF_SEPARATOR, MF_STRING, MSG,
    NOTIFYICONDATAW, NOTIFYICON_VERSION_4, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIM_SETVERSION, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_COMMAND,
    WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONDBLCLK, WM_RBUTTONUP, WNDCLASSEXW,
};

const WM_TRAY_CALLBACK: u32 = 0x8000 + 1;

const IDM_ENABLED: usize = 1001;
const IDM_DISABLED: usize = 1002;
const IDM_QUIT: usize = 1003;

const WINDOW_CLASS: &[u16] = &[
    b'S' as u16, b'e' as u16, b'c' as u16, b'o' as u16, b'n' as u16, b'd' as u16, b'D' as u16,
    b'i' as u16, b's' as u16, b'p' as u16, b'l' as u16, b'a' as u16, b'y' as u16, b'H' as u16,
    b'o' as u16, b's' as u16, b't' as u16, b'T' as u16, b'r' as u16, b'a' as u16, b'y' as u16,
    b'W' as u16, b'i' as u16, b'n' as u16, b'd' as u16, b'o' as u16, b'w' as u16, 0,
];

/// What the tray asks the host to do.
pub enum TrayCommand {
    /// Switch the host on (true) or off (false).
    SetEnabled(bool),
    /// The user asked to quit the host.
    Quit,
}

/// The tray thread -> host thread channel. The window procedure is a plain `extern "system"`
/// function without captured state, so the channel lives in a process-wide slot.
static COMMANDS: OnceLock<Mutex<Option<Sender<TrayCommand>>>> = OnceLock::new();

/// The hidden window that receives the shell callbacks.
static TRAY_WINDOW: AtomicIsize = AtomicIsize::new(0);

/// The icon handle, kept alive for the lifetime of the process (the shell does not own it).
static TRAY_ICON: AtomicIsize = AtomicIsize::new(0);

/// Whether the host is currently enabled - the tray thread reads it on a double-click.
static ENABLED: AtomicBool = AtomicBool::new(true);

/// Starts the tray icon on its own thread. Returns the channel the host polls for commands.
pub fn start() -> std::io::Result<(Sender<TrayCommand>, std::sync::mpsc::Receiver<TrayCommand>)> {
    let (tx, rx) = std::sync::mpsc::channel::<TrayCommand>();
    *COMMANDS.get_or_init(|| Mutex::new(None)).lock().unwrap() = Some(tx.clone());

    std::thread::Builder::new()
        .name("TrayIcon".into())
        .spawn(move || {
            message_loop();
            // The host is gone: drop the sender so the host's loop sees the channel close.
            if let Some(slot) = COMMANDS.get() {
                *slot.lock().unwrap() = None;
            }
        })?;
    Ok((tx, rx))
}

/// Take a pending command, if any (non-blocking).
pub fn try_recv(rx: &std::sync::mpsc::Receiver<TrayCommand>) -> Option<TrayCommand> {
    rx.try_recv().ok()
}

/// Publish the current power state so the tray can flip it on a double-click.
pub fn set_enabled_state(enabled: bool) {
    ENABLED.store(enabled, Ordering::SeqCst);
}

fn current_enabled() -> bool {
    ENABLED.load(Ordering::SeqCst)
}

/// Refresh the tooltip after the power state changed.
pub fn refresh(enabled: bool) {
    unsafe {
        let hwnd = tray_window();
        if hwnd.is_null() {
            return;
        }
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_TIP,
            szTip: tooltip(enabled),
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

fn tray_window() -> crate::win::HWND {
    TRAY_WINDOW.load(Ordering::SeqCst) as *mut std::ffi::c_void
}

fn send_command(cmd: TrayCommand) {
    if let Some(slot) = COMMANDS.get() {
        let guard = slot.lock().unwrap();
        if let Some(tx) = guard.as_ref() {
            let _ = tx.send(cmd);
        }
    }
}

fn message_loop() {
    unsafe {
        let instance = crate::win::GetModuleHandleW(std::ptr::null());

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            lpszClassName: WINDOW_CLASS.as_ptr(),
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let title: Vec<u16> = "SecondDisplay\0".encode_utf16().collect();
        let hwnd = CreateWindowExW(
            0,
            WINDOW_CLASS.as_ptr(),
            title.as_ptr(),
            // WS_POPUP: a hidden window without it cannot take the foreground, and the
            // popup menu of the tray closes right after it opens.
            0x80000000,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null_mut(),
        );
        if hwnd.is_null() {
            crate::logline!("[tray] Cannot create the tray window.");
            return;
        }
        TRAY_WINDOW.store(hwnd as isize, Ordering::SeqCst);

        load_icon();
        add_icon(hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) != 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        delete_icon(hwnd);
        let _ = DestroyWindow(hwnd);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: crate::win::HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if msg == WM_TRAY_CALLBACK {
        // With NOTIFYICON_VERSION_4 the low word of lParam carries the event and the high word
        // carries the icon id (NOTIFYICONDATAW documentation).
        let event = (lparam as u32) & 0xFFFF;
        // The events are alternatives, not a bit mask: WM_RBUTTONUP | WM_CONTEXTMENU would be
        // a third, never sent code.
        if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
            unsafe { show_context_menu(hwnd) };
        } else if event == WM_LBUTTONDBLCLK {
            let enabled = current_enabled();
            send_command(TrayCommand::SetEnabled(!enabled));
        }
        return 0;
    }

    if msg == WM_COMMAND {
        handle_command((wparam as u32) & 0xFFFF);
        return 0;
    }

    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn show_context_menu(hwnd: crate::win::HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let enabled = current_enabled();
    let on_flags = if enabled { MF_CHECKED } else { MF_STRING };
    let off_flags = if enabled { MF_STRING } else { MF_CHECKED };

    let item_on: Vec<u16> = "Включить второй дисплей\0".encode_utf16().collect();
    let item_off: Vec<u16> = "Отключить второй дисплей\0".encode_utf16().collect();
    let item_quit: Vec<u16> = "Выход\0".encode_utf16().collect();

    let _ = AppendMenuW(menu, MF_STRING | on_flags, IDM_ENABLED, item_on.as_ptr());
    let _ = AppendMenuW(menu, MF_STRING | off_flags, IDM_DISABLED, item_off.as_ptr());
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    let _ = AppendMenuW(menu, MF_STRING, IDM_QUIT, item_quit.as_ptr());

    let mut pt = crate::win::POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenuEx(
        menu,
        TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
        pt.x,
        pt.y,
        hwnd,
        std::ptr::null(),
    );
    let _ = DestroyMenu(menu);
    handle_command(cmd);
}

fn handle_command(id: u32) {
    match id as usize {
        IDM_ENABLED => send_command(TrayCommand::SetEnabled(true)),
        IDM_DISABLED => send_command(TrayCommand::SetEnabled(false)),
        IDM_QUIT => send_command(TrayCommand::Quit),
        _ => {}
    }
}

/// The icon ships next to the executable (the installer copies it there).
fn icon_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    for name in ["seconddisplay.ico", "SecondDisplay.ico"] {
        let p = dir.join(name);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

unsafe fn load_icon() {
    let Some(path) = icon_path() else {
        crate::logline!("[tray] Icon file not found - using the default application icon.");
        return;
    };
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let h = LoadImageW(
        std::ptr::null_mut(),
        wide.as_ptr(),
        IMAGE_ICON,
        0,
        0,
        LR_LOADFROMFILE | LR_DEFAULTSIZE,
    );
    if h.is_null() {
        crate::logline!("[tray] Cannot load {} - using the default icon.", path.display());
        return;
    }
    TRAY_ICON.store(h as isize, Ordering::SeqCst);
}

unsafe fn add_icon(hwnd: crate::win::HWND) {
    let icon = TRAY_ICON.load(Ordering::SeqCst) as *mut std::ffi::c_void;
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY_CALLBACK,
        hIcon: icon,
        szTip: tooltip(current_enabled()),
        ..Default::default()
    };
    if Shell_NotifyIconW(NIM_ADD, &data) == 0 {
        crate::logline!("[tray] Shell_NotifyIcon(NIM_ADD) failed.");
        return;
    }
    data.uTimeout = NOTIFYICON_VERSION_4; // the union member is named uVersion
    let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
}

unsafe fn delete_icon(hwnd: crate::win::HWND) {
    let data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    let icon = TRAY_ICON.swap(0, Ordering::SeqCst);
    if icon != 0 {
        let _ = DestroyIcon(icon as *mut std::ffi::c_void);
    }
}

fn tooltip(enabled: bool) -> [u16; 128] {
    let text = if enabled {
        "SecondDisplay: включено (второй дисплей активен)"
    } else {
        "SecondDisplay: выключено (второй дисплей отключён)"
    };
    let mut out = [0u16; 128];
    for (i, ch) in text.encode_utf16().take(127).enumerate() {
        out[i] = ch;
    }
    out
}
