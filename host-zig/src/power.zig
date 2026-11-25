//! Whether the host is allowed to work: keep the virtual display up and stream to the tablet.
//!
//! The state lives in `%LOCALAPPDATA%\SecondDisplay\enabled.flag` so it survives a restart
//! (the scheduled task restarts the host after a crash, and the user must not have to toggle it
//! back). The file is the single source of truth: the tray reads it on startup, so a host started
//! by the task behaves exactly like the one the user switched off in the tray.

const std = @import("std");

/// The current state.
var enabled: bool = true;

/// Path of the flag file: `%LOCALAPPDATA%\SecondDisplay\enabled.flag`.
fn flagPath(buf: []u8) ?[]const u8 {
    const base = std.process.getEnvVarOwned(std.heap.page_allocator, "LOCALAPPDATA") catch {
        return null;
    };
    defer std.heap.page_allocator.free(base);
    const path = std.fmt.bufPrint(buf, "{s}\\SecondDisplay\\enabled.flag", .{base}) catch return null;
    return path;
}

/// Read the persisted state. A missing or broken flag file means "enabled" - the host must
/// work out of the box.
pub fn load() bool {
    var buf: [512]u8 = undefined;
    const path = flagPath(&buf) orelse return true;
    const file = std.fs.openFileAbsolute(path, .{}) catch return true;
    defer file.close();
    var text: [64]u8 = undefined;
    const n = file.read(&text) catch return true;
    const trimmed = std.mem.trim(u8, text[0..n], " \t\r\n");
    if (trimmed.len == 0) return true;
    if (std.mem.eql(u8, trimmed, "0")) return false;
    if (std.mem.eql(u8, trimmed, "1")) return true;
    // Anything that is not an explicit "off" marker counts as enabled, so a corrupted file
    // never silently disables the host.
    const lower = std.ascii.allocLowerString(std.heap.page_allocator, trimmed) catch return true;
    defer std.heap.page_allocator.free(lower);
    const off = [_][]const u8{ "off", "false", "disabled", "no" };
    for (off) |marker| {
        if (std.mem.indexOf(u8, lower, marker) != null) return false;
    }
    return true;
}

/// Switch the host on or off and persist the choice.
pub fn setEnabled(value: bool) void {
    enabled = value;
    save();
}

/// The current state.
pub fn isEnabled() bool {
    return enabled;
}

fn save() void {
    var buf: [512]u8 = undefined;
    const path = flagPath(&buf) orelse return;
    const dir = std.fs.path.dirname(path) orelse return;
    std.fs.cwd().makePath(dir) catch {};
    const file = std.fs.createFileAbsolute(path, .{ .truncate = true }) catch return;
    defer file.close();
    file.writeAll(if (enabled) "1" else "0") catch {};
}
