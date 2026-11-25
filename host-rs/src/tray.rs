//! System-tray icon: switch the host on/off and quit it without killing the process.
//!
//! Built directly on the shell API (`Shell_NotifyIconW` + a hidden message window), the same way
//! the C# host does it, so the tray behaves identically in every host implementation
//! (C#, Rust, native Rust, asm, HolyC, Zig).

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, OnceLock};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, HICON, IMAGE_ICON, LoadImageW,
    LR_DEFAULTSIZE, LR_LOADFROMFILE, PostQuitMessage, RegisterClassExW, SetForegroundWindow,
    TrackPopupMenuEx, TranslateMessage, MF_CHECKED, MF_SEPARATOR, MF_STRING, MSG, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONDBLCLK, WM_RBUTTONUP,
    WNDCLASSEXW,
};

const WM_TRAY_CALLBACK: u32 = 0x8000 + 1;

const IDM_ENABLED: usize = 1001;
const IDM_DISABLED: usize = 1002;
const IDM_QUIT: usize = 1003;

const WINDOW_CLASS: PCWSTR = w!("SecondDisplayHostTrayWindow");

const TPM_RIGHTBUTTON: u32 = 0x0002;
const TPM_RETURNCMD: u32 = 0x0100;
const TPM_NONOTIFY: u32 = 0x0080;

/// What the tray asks the host to do.
pub enum TrayCommand {
    /// Switch the host on (true) or off (false).
    SetEnabled(bool),
    /// The user asked to quit the host.
    Quit,
}

/// The tray thread -> host thread channel. The window procedure is a plain `extern "system"`
/// function without captured state, so the channel has to live in a process-wide slot.
static COMMANDS: OnceLock<Mutex<Option<Sender<TrayCommand>>>> = OnceLock::new();

/// The hidden window that receives the shell callbacks.
static TRAY_WINDOW: AtomicIsize = AtomicIsize::new(0);

/// The icon handle, kept alive for the lifetime of the process (the shell does not own it).
static TRAY_ICON: AtomicIsize = AtomicIsize::new(0);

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

/// Refresh the tooltip after the power state changed.
pub fn refresh(enabled: bool) {
    unsafe {
        let hwnd = tray_window();
        if hwnd.0.is_null() {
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

fn tray_window() -> HWND {
    HWND(TRAY_WINDOW.load(Ordering::SeqCst) as *mut std::ffi::c_void)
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
        let instance = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(e) => {
                crate::logline!("[tray] GetModuleHandle failed: {e}");
                return;
            }
        };

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance.into(),
            lpszClassName: WINDOW_CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let hwnd = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            WINDOW_CLASS,
            w!("SecondDisplay"),
            // WS_POPUP: a hidden window without it cannot take the foreground, and the
            // popup menu of the tray closes right after it opens.
            WINDOW_STYLE(0x80000000),
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                crate::logline!("[tray] Cannot create the tray window: {e}");
                return;
            }
        };
        TRAY_WINDOW.store(hwnd.0 as isize, Ordering::SeqCst);

        load_icon();
        add_icon(hwnd);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        delete_icon(hwnd);
        let _ = DestroyWindow(hwnd);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_TRAY_CALLBACK {
        // With NOTIFYICON_VERSION_4 the low word of lParam carries the event and the high word
        // carries the icon id (NOTIFYICONDATAW documentation).
        let event = (lparam.0 as u32) & 0xFFFF;
        // The events are alternatives, not a bit mask: WM_RBUTTONUP | WM_CONTEXTMENU would be
        // a third, never sent code.
        if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
            unsafe { show_context_menu(hwnd) };
        } else if event == WM_LBUTTONDBLCLK {
            let enabled = current_enabled();
            send_command(TrayCommand::SetEnabled(!enabled));
        }
        return LRESULT(0);
    }

    if msg == WM_COMMAND {
        handle_command((wparam.0 as u32) & 0xFFFF);
        return LRESULT(0);
    }

    if msg == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }

    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Whether the host is currently enabled - the tray thread reads it when the user double-clicks.
static ENABLED: AtomicBool = AtomicBool::new(true);

/// Publish the current power state so the tray can flip it on a double-click.
pub fn set_enabled_state(enabled: bool) {
    ENABLED.store(enabled, Ordering::SeqCst);
}

fn current_enabled() -> bool {
    ENABLED.load(Ordering::SeqCst)
}

unsafe fn show_context_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let enabled = current_enabled();
    let on_flags = if enabled { MF_CHECKED } else { MF_STRING };
    let off_flags = if enabled { MF_STRING } else { MF_CHECKED };
    let _ = AppendMenuW(menu, MF_STRING | on_flags, IDM_ENABLED, w!("Включить второй дисплей"));
    let _ = AppendMenuW(menu, MF_STRING | off_flags, IDM_DISABLED, w!("Отключить второй дисплей"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, IDM_QUIT, w!("Выход"));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    // The owner has to be in the foreground, otherwise Windows closes the popup menu right
    // after it opens.
    let _ = SetForegroundWindow(hwnd);
    // With TPM_RETURNCMD the function returns the menu item id directly.
    let cmd = TrackPopupMenuEx(
        menu,
        TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
        pt.x,
        pt.y,
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);
    handle_command(cmd.0 as u32);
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
    match LoadImageW(
        None,
        PCWSTR(wide.as_ptr()),
        IMAGE_ICON,
        0,
        0,
        LR_LOADFROMFILE | LR_DEFAULTSIZE,
    ) {
        Ok(h) => TRAY_ICON.store(h.0 as isize, Ordering::SeqCst),
        Err(e) => crate::logline!("[tray] Cannot load {}: {e}", path.display()),
    }
}

unsafe fn add_icon(hwnd: HWND) {
    let icon = HICON(TRAY_ICON.load(Ordering::SeqCst) as *mut std::ffi::c_void);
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
    if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
        crate::logline!("[tray] Shell_NotifyIcon(NIM_ADD) failed.");
        return;
    }
    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
}

unsafe fn delete_icon(hwnd: HWND) {
    let mut data = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    };
    let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    // The icon handle belongs to us: LoadImageW with LR_LOADFROMFILE does not share it.
    let icon = HICON(TRAY_ICON.swap(0, Ordering::SeqCst) as *mut std::ffi::c_void);
    if !icon.is_invalid() {
        let _ = DestroyIcon(icon);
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
