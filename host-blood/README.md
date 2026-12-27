# host-blood — SecondDisplay host in Blood

Parallel port of the SecondDisplay host written in [Blood](https://blood-lang.org/) (0.0.25, pre-alpha).
Built side-by-side with the other hosts; the working host is untouched.

## Status (milestone 1, 2026-12-27)

Working and tested:
- Win32 FFI surface (kernel32/user32/shell32/psapi) — mutex, priority, desktop bind, UAC check;
- single-instance mutex `Global\SecondDisplayHost`, high priority, log `%LOCALAPPDATA%\SecondDisplay\host-blood.log` with `.prev` rotation;
- `enabled.flag` persistence;
- adb executable resolution, `adb devices` parsing, readiness shell probe + strict raw dumpsys parser (3 tests);
- wire protocol helpers: PING/READY/VIDEO packets, HEVC keyframe detection (3 tests);
- CLI `--probe`, `--version`, `--help`.

Not ported yet: tray icon, VDD control/orchestrator, input injection, DXGI capture, Media Foundation HEVC encoder, streaming server, installer.

## Build

```powershell
powershell -ExecutionPolicy Bypass -File host-blood\build.ps1
host-blood\host-blood.exe --probe
```

Requires Blood 0.0.25+ (`%LOCALAPPDATA%\Programs\Blood`), clang/lld-link/Windows SDK.
