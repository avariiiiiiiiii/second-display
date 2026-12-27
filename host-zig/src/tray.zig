//! System-tray icon: switch the host on/off and quit it without killing the process.
//!
//! Built directly on the shell API (`Shell_NotifyIconW` + a hidden message window), the same way
//! the C# host does it, so the tray behaves identically in every host implementation
//! (C#, Rust, native Rust, asm, HolyC, Zig).

const std = @import("std");
const w = @import("win.zig");

pub const Command = union(enum) {
    set_enabled: bool,
    quit,
};

const WM_TRAY_CALLBACK: u32 = 0x8000 + 1;

const IDM_ENABLED: usize = 1001;
const IDM_DISABLED: usize = 1002;
const IDM_QUIT: usize = 1003;

const class_name = "SecondDisplayHostTrayWindow";

var tray_window: ?*anyopaque = null;
var tray_icon: ?*anyopaque = null;
var enabled_state: bool = true;

/// The command the tray produced last (the Zig host polls this from its main loop).
/// The tray thread writes it and the main thread reads it, so the access is guarded by a
/// spin lock: a plain variable would be a data race and would lose a command if two
/// arrived in a row.
var pending: ?Command = null;
var pending_lock: std.atomic.Value(u32) = std.atomic.Value(u32).init(0);

/// Publish the current power state so the tray can flip it on a double-click.
pub fn setEnabled(enabled: bool) void {
    enabled_state = enabled;
}

/// Take the pending command, if any.
pub fn takeCommand() ?Command {
    _ = pending_lock.cmpxchgStrong(0, 1, .acquire, .monotonic);
    const c = pending;
    pending = null;
    _ = pending_lock.cmpxchgStrong(1, 0, .release, .monotonic);
    return c;
}

fn sendCommand(cmd: Command) void {
    _ = pending_lock.cmpxchgStrong(0, 1, .acquire, .monotonic);
    pending = cmd;
    _ = pending_lock.cmpxchgStrong(1, 0, .release, .monotonic);
}

fn utf16z(comptime text: []const u8) [*:0]const u16 {
    return std.unicode.utf8ToUtf16LeStringLiteral(text).ptr;
}

extern "shell32" fn Shell_NotifyIconW(message: u32, data: *const w.NotifyIconDataW) callconv(.C) w.BOOL;

fn tooltip(text: []const u8) [128]u16 {
    var out: [128]u16 = undefined;
    @memset(&out, 0);
    var buf: [256]u16 = undefined;
    const n = std.unicode.utf8ToUtf16Le(&buf, text) catch return out;
    const copy = @min(n, 127);
    @memcpy(out[0..copy], buf[0..copy]);
    return out;
}

fn iconPath(buf: []u8) ?[]const u8 {
    const len = w.GetModuleFileNameA(null, buf.ptr, @intCast(buf.len));
    if (len == 0) return null;
    var path = buf[0..len];
    // Cut the file name: the icon ships next to the executable.
    if (std.mem.lastIndexOfScalar(u8, path, '\\')) |i| {
        path = path[0 .. i + 1];
    }
    const names = [_][]const u8{ "seconddisplay.ico", "SecondDisplay.ico" };
    for (names) |name| {
        var full: [1200]u8 = undefined;
        if (path.len + name.len + 1 > full.len) continue;
        @memcpy(full[0..path.len], path);
        @memcpy(full[path.len .. path.len + name.len], name);
        full[path.len + name.len] = 0;
        const full_ptr: [*:0]const u8 = @ptrCast(full[0..].ptr);
        if (w.GetFileAttributesA(full_ptr) != 0xFFFFFFFF) return full[0 .. path.len + name.len];
    }
    return null;
}

fn wndProc(hwnd: ?*anyopaque, msg: u32, wparam: usize, lparam: isize) callconv(.C) isize {
    if (msg == WM_TRAY_CALLBACK) {
        // With NOTIFYICON_VERSION_4 the low word of lParam carries the event and the high word
        // carries the icon id (NOTIFYICONDATAW documentation).
        const event: u32 = @as(u32, @truncate(@as(u64, @bitCast(lparam)))) & 0xFFFF;
        switch (event) {
            w.WM_RBUTTONUP, w.WM_CONTEXTMENU => showContextMenu(hwnd),
            w.WM_LBUTTONDBLCLK => sendCommand(.{ .set_enabled = !enabled_state }),
            else => {},
        }
        return 0;
    }

    if (msg == w.WM_COMMAND) {
        handleCommand(@truncate(@as(u64, @bitCast(wparam))));
        return 0;
    }

    if (msg == w.WM_DESTROY) {
        w.PostQuitMessage(0);
        return 0;
    }

    return w.DefWindowProcW(hwnd, msg, wparam, lparam);
}

fn handleCommand(id: u32) void {
    switch (id) {
        IDM_ENABLED => sendCommand(.{ .set_enabled = true }),
        IDM_DISABLED => sendCommand(.{ .set_enabled = false }),
        IDM_QUIT => sendCommand(.quit),
        else => {},
    }
}

fn showContextMenu(hwnd: ?*anyopaque) void {
    const menu = w.CreatePopupMenu() orelse return;
    const on_flags: u32 = if (enabled_state) w.MF_CHECKED else w.MF_STRING;
    const off_flags: u32 = if (enabled_state) w.MF_STRING else w.MF_CHECKED;
    _ = w.AppendMenuW(menu, w.MF_STRING | on_flags, IDM_ENABLED, utf16z("Включить второй дисплей"));
    _ = w.AppendMenuW(menu, w.MF_STRING | off_flags, IDM_DISABLED, utf16z("Отключить второй дисплей"));
    _ = w.AppendMenuW(menu, w.MF_SEPARATOR, 0, null);
    _ = w.AppendMenuW(menu, w.MF_STRING, IDM_QUIT, utf16z("Выход"));

    var pt: w.Point = .{ .x = 0, .y = 0 };
    _ = w.GetCursorPos(&pt);
    _ = w.SetForegroundWindow(hwnd);
    const cmd = w.TrackPopupMenuEx(
        menu,
        w.TPM_RIGHTBUTTON | w.TPM_RETURNCMD | w.TPM_NONOTIFY,
        pt.x,
        pt.y,
        hwnd,
        null,
    );
    _ = w.DestroyMenu(menu);
    handleCommand(cmd);
}

fn addIcon(hwnd: ?*anyopaque) void {
    var data: w.NotifyIconDataW = std.mem.zeroes(w.NotifyIconDataW);
    data.cbSize = @sizeOf(w.NotifyIconDataW);
    data.hWnd = hwnd;
    data.uID = 1;
    data.uFlags = w.NIF_MESSAGE | w.NIF_ICON | w.NIF_TIP;
    data.uCallbackMessage = WM_TRAY_CALLBACK;
    data.hIcon = tray_icon;
    data.szTip = tooltip(if (enabled_state)
        "SecondDisplay: включено (второй дисплей активен)"
    else
        "SecondDisplay: выключено (второй дисплей отключён)");

    if (Shell_NotifyIconW(w.NIM_ADD, &data) == 0) {
        w.logz("Tray: Shell_NotifyIcon(NIM_ADD) failed.\n", .{});
        return;
    }
    data.uVersion = w.NOTIFYICON_VERSION_4;
    _ = Shell_NotifyIconW(w.NIM_SETVERSION, &data);
}

/// Refresh the tooltip after the power state changed.
pub fn refresh(enabled: bool) void {
    enabled_state = enabled;
    const hwnd = tray_window orelse return;
    var data: w.NotifyIconDataW = std.mem.zeroes(w.NotifyIconDataW);
    data.cbSize = @sizeOf(w.NotifyIconDataW);
    data.hWnd = hwnd;
    data.uID = 1;
    data.uFlags = w.NIF_TIP;
    data.szTip = tooltip(if (enabled)
        "SecondDisplay: включено (второй дисплей активен)"
    else
        "SecondDisplay: выключено (второй дисплей отключён)");
    _ = Shell_NotifyIconW(w.NIM_MODIFY, &data);
}

/// Starts the tray icon: creates the hidden window, loads the icon and pumps messages.
pub fn start() void {
    const instance = w.GetModuleHandleA(null);

    var wc: w.WndClassExW = std.mem.zeroes(w.WndClassExW);
    wc.cbSize = @sizeOf(w.WndClassExW);
    wc.lpfnWndProc = wndProc;
    wc.hInstance = instance;
    wc.lpszClassName = utf16z(class_name);
    _ = w.RegisterClassExW(&wc);

    const hwnd = w.CreateWindowExW(
        0,
        utf16z(class_name),
        utf16z("SecondDisplay"),
        // WS_POPUP: a hidden window without it cannot take the foreground, and the
        // popup menu of the tray closes right after it opens.
        0x80000000,
        0,
        0,
        0,
        0,
        null,
        null,
        instance,
        null,
    );
    if (hwnd == null) {
        w.logz("Tray: cannot create the tray window.\n", .{});
        return;
    }
    tray_window = hwnd;

    var path_buf: [1200]u8 = undefined;
    if (iconPath(&path_buf)) |path| {
        var wide_buf: [1300]u16 = undefined;
        const n = std.unicode.utf8ToUtf16Le(&wide_buf, path) catch 0;
        wide_buf[n] = 0;
        const wide_ptr: [*:0]const u16 = @ptrCast(wide_buf[0..].ptr);
        tray_icon = w.LoadImageW(
            null,
            wide_ptr,
            w.IMAGE_ICON,
            0,
            0,
            w.LR_LOADFROMFILE | w.LR_DEFAULTSIZE,
        );
        if (tray_icon == null) {
            w.logz("Tray: cannot load the icon (using the default one).\n", .{});
        }
    } else {
        w.logz("Tray: icon file not found (using the default one).\n", .{});
    }

    addIcon(hwnd);

    var msg: w.Message = undefined;
    while (w.GetMessageW(&msg, null, 0, 0) != 0) {
        _ = w.TranslateMessage(&msg);
        _ = w.DispatchMessageW(&msg);
    }
}
