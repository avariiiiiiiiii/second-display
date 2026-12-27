const std = @import("std");
const w = @import("win.zig");
const cap = @import("capture.zig");
const enc = @import("encoder.zig");
const inp = @import("input.zig");
const adb = @import("adblink.zig");
const vdd = @import("vdd.zig");
const tray = @import("tray.zig");
const power = @import("power.zig");

/// Whether the host may work (the tray switch).
var host_enabled: bool = true;

pub const PORT: u16 = 27315;
/// Actually bound listen port (ephemeral: the OS picks it, adb reverse maps tablet 27315 to it).
var listen_port: u16 = PORT;
/// Stream settings (CLI: --fps 30|60|90|120, --bitrate 12..20).
var stream_fps: u32 = 30;
var stream_bitrate_bps: u32 = 12_000_000;

fn memoryWatchdog() void {
    while (true) {
        w.Sleep(60_000);
        var c: w.ProcessMemoryCounters = std.mem.zeroes(w.ProcessMemoryCounters);
        c.cb = @sizeOf(w.ProcessMemoryCounters);
        if (w.GetProcessMemoryInfo(w.GetCurrentProcess(), &c, c.cb) != 0) {
            const commit_mb = c.pagefile_usage / (1024 * 1024);
            const ws_mb = c.working_set_size / (1024 * 1024);
            w.logz("[mem] commit {d} MB, working set {d} MB\n", .{ commit_mb, ws_mb });
            if (commit_mb > 8000 or ws_mb > 300) {
                w.logz("Host memory limit exceeded (commit {d} MB, working set {d} MB) - exiting so the task restarts us clean\n", .{ commit_mb, ws_mb });
                std.process.exit(1);
            }
        }
    }
}
const PKT_HELLO: u8 = 0x01;
const PKT_READY: u8 = 0x02;
const PKT_VIDEO: u8 = 0x10;
const PKT_PING: u8 = 0x30;
const CODEC_H265: u8 = 2;

var client_alive = std.atomic.Value(bool).init(false);

// ---------------------------------------------------------------- packets

fn sendPacket(sock: w.Socket, pkt_type: u8, payload: []const u8) bool {
    var hdr: [5]u8 = undefined;
    hdr[0] = pkt_type;
    inp.writeU32(hdr[1..5], @intCast(payload.len));
    if (w.sockWrite(sock, &hdr) <= 0) return false;
    if (payload.len > 0) {
        if (w.sockWrite(sock, payload) <= 0) return false;
    }
    return true;
}

fn sendVideo(sock: w.Socket, pts_us: i64, key: u8, data: []const u8) void {
    if (!client_alive.load(.acquire)) return;
    var hdr: [5]u8 = undefined;
    hdr[0] = PKT_VIDEO;
    inp.writeU32(hdr[1..5], @intCast(9 + data.len));
    var meta: [9]u8 = undefined;
    @memcpy(meta[0..8], std.mem.asBytes(&pts_us));
    meta[8] = key;
    if (w.sockWrite(sock, &hdr) <= 0 or w.sockWrite(sock, &meta) <= 0 or
        (data.len > 0 and w.sockWrite(sock, data) <= 0))
    {
        client_alive.store(false, .release);
    }
}

fn sendReady(sock: w.Socket) void {
    var buf: [13]u8 = undefined;
    inp.writeU32(buf[0..4], cap.STREAM_W);
    inp.writeU32(buf[4..8], cap.STREAM_H);
    inp.writeU32(buf[8..12], stream_fps);
    buf[12] = CODEC_H265;
    if (sendPacket(sock, PKT_READY, &buf)) {
        w.logz("READY sent ({d}x{d} refresh={d} codec={d})\n", .{ cap.STREAM_W, cap.STREAM_H, stream_fps, CODEC_H265 });
    }
}

fn handshake(sock: w.Socket) bool {
    var hdr: [5]u8 = undefined;
    if (!w.sockReadAll(sock, &hdr)) return false;
    const pkt_type = hdr[0];
    const len = inp.readU32(hdr[1..5]);
    if (len > 256) return false;
    var body: [256]u8 = undefined;
    if (len > 0 and !w.sockReadAll(sock, body[0..len])) return false;

    w.logz("Handshake: packet type=0x{X:0>2} len={d}\n", .{ pkt_type, len });
    if (pkt_type != PKT_HELLO) return false;
    if (len >= 8) {
        const cw = inp.readU32(body[0..4]);
        const ch = inp.readU32(body[4..8]);
        w.logz("Client HELLO: wants {d}x{d}\n", .{ cw, ch });
    }
    return true;
}

// ------------------------------------------------------------- input pump

const InputArgs = struct { sock: w.Socket };

fn inputThreadMain(arg: InputArgs) void {
    const sock = arg.sock;
    var hdr: [5]u8 = undefined;
    var pay: [1024]u8 = undefined;

    while (client_alive.load(.acquire)) {
        if (!w.sockReadAll(sock, &hdr)) break;
        const pkt_type = hdr[0];
        const len = inp.readU32(hdr[1..5]);
        if (len > pay.len) break;
        if (len > 0 and !w.sockReadAll(sock, pay[0..len])) break;

        if (pkt_type == inp.PKT_TOUCH) {
            if (len >= 10) {
                inp.injectTouch(pay[0], inp.readF32(pay[2..6]), inp.readF32(pay[6..10]));
            }
        } else if (pkt_type == inp.PKT_KEY) {
            if (len >= 7) {
                const key_code = inp.readU16(pay[1..3]);
                const meta = inp.readU32(pay[3..7]);
                const scan: u16 = if (len >= 9) inp.readU16(pay[7..9]) else 0;
                inp.injectKey(pay[0], key_code, meta, scan);
            }
        } else if (pkt_type == inp.PKT_SCROLL) {
            if (len >= 8) {
                inp.injectScroll(inp.readF32(pay[0..4]), inp.readF32(pay[4..8]));
            }
        }
        // PING and unknown types: payload consumed, nothing to do.
    }

    client_alive.store(false, .release);
}

// --------------------------------------------------------------- session

fn serveOnce(listen_sock: w.Socket) void {
    var addr: w.SockAddrIn = std.mem.zeroes(w.SockAddrIn);
    var addr_len: i32 = @sizeOf(w.SockAddrIn);
    const client = w.accept(listen_sock, &addr, &addr_len);
    if (client == w.INVALID_SOCKET or client < 0) return;

    var opt: i32 = 1;
    _ = w.setsockopt(client, w.IPPROTO_TCP, w.TCP_NODELAY, std.mem.asBytes(&opt), 4);
    const sndbuf: i32 = 524288;
    _ = w.setsockopt(client, w.SOL_SOCKET, w.SO_SNDBUF, std.mem.asBytes(&sndbuf), 4);

    w.logz("Client connected\n", .{});

    if (!handshake(client)) {
        w.logz("Handshake failed with client\n", .{});
        w.sockClose(client);
        return;
    }

    client_alive.store(true, .release);
    sendReady(client);

    if (!cap.captureInit()) {
        w.logz("CaptureInit failed\n", .{});
        captureFailCleanup();
        w.sockClose(client);
        return;
    }

    if (!enc.encoderInit(cap.STREAM_W, cap.STREAM_H, stream_fps, stream_bitrate_bps, sendVideo)) {
        w.logz("EncoderInit failed\n", .{});
        enc.encoderCleanup();
        captureFailCleanup();
        w.sockClose(client);
        return;
    }

    var input_thread: ?std.Thread = null;
    if (std.Thread.spawn(.{}, inputThreadMain, .{InputArgs{ .sock = client }})) |t| {
        input_thread = t;
    } else |e| {
        w.logz("Warning: input thread spawn failed: {s}\n", .{@errorName(e)});
    }

    // Warmup: let the desktop compositor initialize.
    var warm: i32 = 0;
    while (warm < 5) : (warm += 1) {
        _ = cap.captureScreen();
        w.Sleep(16);
    }

    const qpc_start = w.qpcNow();
    var qpc_last_progress = w.qpcNow();
    var last_ping = w.qpcNow();
    var last_bytes: i64 = enc.bytes_encoded;
    var frame_idx: i64 = 0;
    var last_feed: i64 = 0;

    w.logz("Starting video streaming loop @{d} fps, bitrate {d} bps...\n", .{ stream_fps, stream_bitrate_bps });
    const frame_dur_us: i64 = @divTrunc(1_000_000, @as(i64, @intCast(stream_fps)));
    const frame_dur_hns: i64 = @divTrunc(10_000_000, @as(i64, @intCast(stream_fps)));

    while (client_alive.load(.acquire)) {
        // Cursor first: zero-latency pointer response.
        var alive = client_alive.load(.acquire);
        inp.sendCursorPacket(client, &alive);
        if (!alive) {
            client_alive.store(false, .release);
            break;
        }

        const now = w.qpcNow();
        const pts_us = @divTrunc((now - qpc_start) * 1_000_000, w.qpcFreq());

        enc.encoderPollEvents(client);

        if (enc.enc_need_input) {
            if (cap.captureScreen()) {
                if (enc.encoderFeedNv12(cap.frame_nv12[0..], pts_us, frame_dur_hns)) {
                    frame_idx += 1;
                    last_feed = now;
                }
            } else if (cap.has_valid_frame) {
                // Static desktop: re-send the last frame at the session's 30 fps rate, exactly
                // like the C#/Rust reference hosts. A slower keepalive starves the encoder and
                // makes the tablet reconnect every ~5 s.
                const idle_us = @divTrunc((now - last_feed) * 1_000_000, w.qpcFreq());
                if (idle_us >= frame_dur_us) {
                    if (enc.encoderFeedNv12(cap.frame_nv12[0..], pts_us, frame_dur_hns)) {
                        frame_idx += 1;
                        last_feed = now;
                    }
                }
            }
        }

        if (!enc.enc_is_async) {
            enc.encoderDrainOutput(client);
        }

        // Watchdog + ping: keep the client's read timeout satisfied during stalls.
        if (enc.bytes_encoded != last_bytes) {
            last_bytes = enc.bytes_encoded;
            qpc_last_progress = now;
        } else {
            const stall_us = @divTrunc((now - qpc_last_progress) * 1_000_000, w.qpcFreq());
            // Heartbeat every 2 s while there is no video, like the reference hosts:
            // the client then survives an encoder stall/recreate without reconnecting.
            if (@divTrunc((now - last_ping) * 1_000_000, w.qpcFreq()) > 2_000_000) {
                _ = sendPacket(client, PKT_PING, &[_]u8{});
                last_ping = now;
            }
            if (frame_idx > 5 and stall_us > 6_000_000) {
                w.logz("Watchdog: streaming stall detected (>6s), resetting session...\n", .{});
                client_alive.store(false, .release);
                break;
            }
        }

        w.Sleep(8);
    }

    w.logz("Client session ended\n", .{});
    client_alive.store(false, .release);

    w.sockClose(client);
    if (input_thread) |t| {
        t.join();
        inp.releaseAllKeys();
    }

    enc.encoderCleanup();
    cap.captureCleanup();
}

fn captureFailCleanup() void {
    cap.captureCleanup();
}

// --------------------------------------------------------------- watcher

fn watcherMain() void {
    var was_ready = adb.tabletReady();
    if (!was_ready) {
        // First adb round-trip can race the server waking up: recheck once
        // before deciding to flap the virtual display off.
        w.Sleep(700);
        was_ready = adb.tabletReady();
    }
    if (was_ready) {
        w.logz("Startup: tablet ready. Ensuring VDD enabled...\n", .{});
        vdd.enable();
        adb.setupReverse(listen_port);
    } else {
        w.logz("Startup: waiting for an unlocked tablet. Ensuring VDD disabled...\n", .{});
        vdd.disable();
    }
    var missing_polls: i32 = 0;
    var present_polls: i32 = 0;
    var poll_cycle: i64 = 0;

    while (true) {
        w.Sleep(500);
        poll_cycle += 1;

        // Tray commands: on/off the host, or quit.
        if (tray.takeCommand()) |cmd| {
            switch (cmd) {
                .set_enabled => |enabled| {
                    host_enabled = enabled;
                    tray.setEnabled(enabled);
                    // Persist the choice, so it survives a restart of the host.
                    power.setEnabled(enabled);
                    // The tooltip has to follow the state, otherwise the icon keeps
                    // advertising the old one.
                    tray.refresh(enabled);
                    if (!enabled) {
                        w.logz("Tray: host disabled - stopping the stream and the virtual display.\n", .{});
                        client_alive.store(false, .release);
                        adb.stopClient();
                        vdd.disable();
                    } else {
                        w.logz("Tray: host enabled - waiting for the tablet.\n", .{});
                    }
                },
                .quit => {
                    w.logz("Tray: quit requested.\n", .{});
                    vdd.disable();
                    std.process.exit(0);
                },
            }
        }

        if (!host_enabled) continue;

        const ready = adb.tabletReady();
        if (!ready) {
            missing_polls += 1;
            present_polls = 0;
        } else {
            missing_polls = 0;
            present_polls += 1;
        }

        if (ready) {
            // Debounce the connect edge: USB re-enumeration flaps adb for a poll or two.
            if (!was_ready and present_polls >= 2) {
                w.logz("Tablet ready. Enabling Virtual Display Driver...\n", .{});
                vdd.enable();
                w.Sleep(1500);
                adb.setupReverse(listen_port);
                adb.amStartClient();
                was_ready = true;
            } else if (was_ready and !client_alive.load(.acquire)) {
                if (@mod(poll_cycle, 6) == 0) {
                    adb.setupReverse(listen_port);
                    adb.amStartClient();
                }
            }
        } else {
            if (was_ready and missing_polls >= 2) {
                w.logz("Tablet no longer ready. Disabling Virtual Display Driver...\n", .{});
                client_alive.store(false, .release);
                vdd.disable();
                was_ready = false;
            }
        }
    }
}

// ------------------------------------------------------------------ main

fn ctrlHandler(ctrl_type: u32) callconv(.C) w.BOOL {
    _ = ctrl_type;
    w.logz("Process terminating -> Disabling Virtual Display Driver...\n", .{});
    vdd.disable();
    return 0;
}

/// The tray icon runs its own message loop on this thread.
fn trayMain() void {
    tray.start();
}

fn relaunchElevated() bool {
    if (w.IsUserAnAdmin() != 0) return false;
    var exe_buf: [512]u8 = undefined;
    const n = w.GetModuleFileNameA(null, &exe_buf, exe_buf.len);
    if (n == 0 or n >= exe_buf.len) return false;
    exe_buf[n] = 0;
    // Preserve command-line arguments (quoted) across the UAC relaunch.
    var params_buf: [2048]u8 = undefined;
    var len: usize = 0;
    if (std.process.argsAlloc(std.heap.page_allocator)) |args| {
        defer std.process.argsFree(std.heap.page_allocator, args);
        for (args[1..], 0..) |arg, i| {
            if (i > 0 and len < params_buf.len) { params_buf[len] = ' '; len += 1; }
            if (len < params_buf.len) { params_buf[len] = '"'; len += 1; }
            for (arg) |ch| {
                if (len + 2 >= params_buf.len) break;
                if (ch == '"') { params_buf[len] = '\\'; len += 1; }
                params_buf[len] = ch;
                len += 1;
            }
            if (len < params_buf.len) { params_buf[len] = '"'; len += 1; }
        }
    } else |_| {}
    params_buf[len] = 0;
    const exe_z: [*:0]const u8 = @ptrCast(&exe_buf);
    const params_z: [*:0]const u8 = @ptrCast(&params_buf);
    _ = w.ShellExecuteA(null, "runas", exe_z, params_z, null, 1);
    return true;
}

fn crashFilter(info: ?*anyopaque) callconv(.C) i32 {
    var code: u32 = 0;
    if (info) |p| {
        const ep: [*]const ?*const anyopaque = @ptrCast(@alignCast(p));
        if (ep[0]) |er| {
            const erp: [*]const u32 = @ptrCast(@alignCast(er));
            code = erp[0];
        }
    }
    w.logz("UNHANDLED EXCEPTION code=0x{X:0>8}\n", .{code});
    return 0; // EXCEPTION_CONTINUE_SEARCH
}

pub fn main() !void {
    _ = w.SetUnhandledExceptionFilter(crashFilter);
    // Manual launch without administrator rights: re-launch elevated (UAC RunAs), like the
    // manifests of the other hosts do. The scheduled task already runs with Highest.
    if (relaunchElevated()) return;
    w.qpcInit();
    _ = w.SetPriorityClass(w.GetCurrentProcess(), w.HIGH_PRIORITY_CLASS);
    // Optional CLI: --fps 30|60|90|120 and --bitrate 12..20 (Mbps).
    if (std.process.argsAlloc(std.heap.page_allocator)) |args| {
        defer std.process.argsFree(std.heap.page_allocator, args);
        var i: usize = 1;
        while (i + 1 < args.len) : (i += 1) {
            if (std.mem.eql(u8, args[i], "--fps")) {
                if (std.fmt.parseInt(u32, args[i + 1], 10)) |v| {
                    if (v == 30 or v == 60 or v == 90 or v == 120) stream_fps = v;
                } else |_| {}
                i += 1;
            } else if (std.mem.eql(u8, args[i], "--bitrate")) {
                if (std.fmt.parseInt(u32, args[i + 1], 10)) |v| {
                    stream_bitrate_bps = @as(u32, @min(@max(v, 12), 20)) * 1_000_000;
                } else |_| {}
                i += 1;
            }
        }
    } else |_| {}
    // DXGI and MF both expect an initialized COM apartment on the calling thread.
    _ = w.CoInitializeEx(null, w.COINIT_MULTITHREADED);

    const mutex = w.CreateMutexA(null, 1, "Global\\SecondDisplayHost");
    if (w.GetLastError() == w.ERROR_ALREADY_EXISTS) {
        w.logz("Another instance of SecondDisplay Host is already running.\n", .{});
        if (mutex) |m| _ = w.CloseHandle(m);
        return;
    }

    w.logz("=== SecondDisplay Zig Host (Windows target) v1.1.0 ===\n", .{});

    _ = w.SetConsoleCtrlHandler(ctrlHandler, 1);

    var wsa: w.WsaData = std.mem.zeroes(w.WsaData);
    if (w.WSAStartup(0x0202, &wsa) != 0) {
        w.logz("WSAStartup failed\n", .{});
        return;
    }

    if (std.Thread.spawn(.{}, memoryWatchdog, .{})) |t| {
        t.detach();
    } else |e| {
        w.logz("Warning: memory watchdog thread spawn failed: {s}\n", .{@errorName(e)});
    }

    // Tray icon: switch the host on/off and quit it without killing the process.
    // The persisted state is the source of truth, so a host started by the scheduled task
    // behaves exactly like the one the user switched off in the tray.
    host_enabled = power.load();
    power.setEnabled(host_enabled);
    tray.setEnabled(host_enabled);
    if (std.Thread.spawn(.{}, trayMain, .{})) |t| {
        t.detach();
    } else |e| {
        w.logz("Warning: tray thread spawn failed: {s}\n", .{@errorName(e)});
    }

    const listen_sock = w.socket(w.AF_INET, w.SOCK_STREAM, w.IPPROTO_TCP);
    if (listen_sock < 0 or listen_sock == w.INVALID_SOCKET) {
        w.logz("Socket creation failed\n", .{});
        _ = w.WSACleanup();
        return;
    }

    var opt: i32 = 1;
    _ = w.setsockopt(listen_sock, w.SOL_SOCKET, w.SO_REUSEADDR, std.mem.asBytes(&opt), 4);

    var addr: w.SockAddrIn = std.mem.zeroes(w.SockAddrIn);
    addr.sin_family = w.AF_INET;
    addr.sin_addr = 0; // INADDR_ANY
    addr.sin_port = 0; // ephemeral: ask the OS for a free port, then map 27315 -> it

    if (w.bind(listen_sock, &addr, @sizeOf(w.SockAddrIn)) != 0) {
        w.logz("Bind to 0.0.0.0:0 failed\n", .{});
        w.sockClose(listen_sock);
        _ = w.WSACleanup();
        return;
    }
    var bound_addr: w.SockAddrIn = std.mem.zeroes(w.SockAddrIn);
    var bound_len: i32 = @sizeOf(w.SockAddrIn);
    if (w.getsockname(listen_sock, &bound_addr, &bound_len) == 0) {
        listen_port = w.htons(bound_addr.sin_port);
    }
    if (w.listen(listen_sock, 128) != 0) {
        w.logz("Listen failed\n", .{});
        w.sockClose(listen_sock);
        _ = w.WSACleanup();
        return;
    }

    w.logz("TCP Server listening on 0.0.0.0:{d} (tablet tcp:27315 -> host tcp:{d})\n", .{ listen_port, listen_port });

    if (std.Thread.spawn(.{}, watcherMain, .{})) |t| {
        t.detach();
    } else |e| {
        w.logz("Warning: watcher thread spawn failed: {s}\n", .{@errorName(e)});
    }

    while (true) {
        serveOnce(listen_sock);
    }
}
