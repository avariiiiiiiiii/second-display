# host-blood — SecondDisplay host in Blood

Parallel port of the SecondDisplay host written in [Blood](https://blood-lang.org/) (0.0.25, pre-alpha).
Built side-by-side with the other hosts; the working host is untouched.

## Status (milestone 3, 2026-12-27)

Working and tested:
- Win32 FFI surface (kernel32/user32/shell32/psapi) — mutex, priority, desktop bind, UAC check;
- single-instance mutex `Global\SecondDisplayHost`, high priority, log `%LOCALAPPDATA%\SecondDisplay\host-blood.log` with `.prev` rotation;
- `enabled.flag` persistence;
- adb executable resolution, `adb devices` parsing, readiness shell probe + strict raw dumpsys parser (3 tests);
- wire protocol helpers: PING/READY/VIDEO packets, HEVC keyframe detection (3 tests);
- CLI `--probe`, `--version`, `--help`;
- TCP server skeleton (`net.blood`): ephemeral listen port, HELLO handshake, READY (1920x1280@30 codec 2), PING heartbeat every 2 s — verified live with a TCP client (`--listen-test`);
- VDD control helpers (`vdd.blood`): `pnputil /enable-device` / `/disable-device` for `ROOT\DISPLAY\0000`;
- auto loop skeleton (`orchestrator.blood`, `--auto`): power flag gate → adb devices → readiness → enable VDD → `adb reverse tcp:27315 tcp:<ephemeral>` → launch client → accept → HELLO/READY → PING heartbeats.

Not ported yet: tray icon, VDD detach-phantom/debounce, input injection, DXGI capture, Media Foundation HEVC encoder, video/cursor streaming, installer.

## Build

```powershell
powershell -ExecutionPolicy Bypass -File host-blood\build.ps1
host-blood\host-blood.exe --probe
```

Requires Blood 0.0.25+ (`%LOCALAPPDATA%\Programs\Blood`), clang/lld-link/Windows SDK.
