# host-blood — SecondDisplay host in Blood

Parallel port of the SecondDisplay host written in [Blood](https://blood-lang.org/) (0.0.25, pre-alpha).
Built side-by-side with the other hosts; the working hosts are untouched.

## Status (milestone 9, 2026-12-27)

Working and tested (`blood check` ok, `blood test` 14/14, `blood build` ok, `smoke.ps1` PASS):
- Win32 FFI surface (kernel32/user32/shell32/psapi/ws2_32/advapi32) — mutex, priority, desktop bind, UAC check, monitor enumeration (active/primary flags);
- single-instance mutex `Global\SecondDisplayHost`, high priority, log `%LOCALAPPDATA%\SecondDisplay\host-blood.log` with `.prev` rotation;
- `enabled.flag` persistence;
- adb executable resolution, `adb devices` parsing, readiness shell probe + strict raw dumpsys parser (3 tests);
- wire protocol helpers: PING/READY/VIDEO/CURSOR packets, HEVC keyframe detection (4 tests);
- CLI `--probe`, `--version`, `--help`;
- TCP server skeleton (`net.blood`): ephemeral listen port, HELLO handshake, READY (1920x1280@30 codec 2), PING heartbeat every 2 s — verified live with a TCP client (`--listen-test`);
- VDD control helpers (`vdd.blood`): `pnputil /enable-device` / `/disable-device` for `ROOT\DISPLAY\0000` with PowerShell `Enable/Disable-PnpDevice` fallback, MTT phantom detection via `EnumDisplayDevicesA`, and detach via FFI `ChangeDisplaySettingsExA(CDS_DETACH)`; `--vdd-test` live;
- auto loop (`orchestrator.blood`, `--auto`): power flag gate → adb devices → readiness → 2-poll debounce (tablet stable 2 polls; missing tablet 2 polls triggers VDD phantom detach/disable) → detach phantom + enable VDD → `adb reverse tcp:27315 tcp:<ephemeral>` → launch client → accept → HELLO/READY → live streaming session → VDD disable on session close; polls tray commands while idle and during the session;
- input module (`input.blood`): SendInput mouse/touch (virtual-desktop mapping) and keyboard VK events, Android→VK mapping, 3 tests; input pump thread reads TOUCH (0x20)/KEY (0x22) packets;
- COM layer via `@indirect` ops works: `dxgi.blood` creates `IDXGIFactory1` via `CreateDXGIFactory1` and enumerates adapters (`--dxgi-test` → 2 adapters);
- **DXGI Desktop Duplication capture works**: `--dxgi-capture-test` → `EnumOutputs` → `QI(IDXGIOutput1)` → `DuplicateOutput` → `D3D11CreateDevice` → `AcquireNextFrame` → staging `CopyResource`/`Map`; persistent `DxgiSession` in `dxgi.blood` selects MTT VDD monitor if present, otherwise primary active monitor, captures actual output dimensions, grabs frames (with access-lost re-duplication), and decodes cursor pointer/visibility + `GetFramePointerShape` BGRA (color/masked/mono) with `GetCursorInfo` Win32 fallback;
- CPU BGRA→NV12 conversion (`convert.blood`, BT.601 limited range, 2x2 box chroma, matching host-native-rs; slice + raw-pointer variants), 2 tests;
- **Media Foundation HEVC encoder (`hevc.blood`)**: `MFStartup`, `MFTEnumEx` hardware HEVC encoder with software/`MFT_ENUM_FLAG_ALL` fallback, `IMFActivate::ActivateObject`, async unlock + low-latency attributes, output HEVC media type (frame size/fps/avg bitrate 12M), input NV12 type, `GetOutputStreamInfo`, QI `IMFMediaEventGenerator`, `ProcessMessage`/`GetEvent`/`ProcessInput`/`ProcessOutput`, `MFCreateMemoryBuffer`/`MFCreateSample`, Annex-B keyframe detection, clean shutdown/release. `--selftest-hevc 12` live: hardware MFT (2 found), 12 frames, 14779 bytes, 1 keyframe, PTS 0..366663 µs;
- **live pipeline**: capture → BGRA→NV12 → HEVC → VIDEO (0x10, PTS µs + keyframe flag) packets, CURSOR (0x11, visible/x/y/w/h/BGRA) sent on change, PING (0x30) on a separate thread; sends serialized with a `std.sync.Mutex`; READY carries actual capture/encode dimensions. `--listen-stream-test 3` live against local TCP client: READY=1920x1080@30 codec=2, ~74 VIDEO packets in 3 s, 1 keyframe, cursor packet with BGRA shape, PING, no encoder/capture faults;
- **tray icon (`tray.blood`)**: `@c_fn` WndProc exported and taken by `@c_symbol` CFn, `RegisterClassA`/`CreateWindowExA`/`GetMessageA`/`DispatchMessageA` message loop on a thread, `Shell_NotifyIconW` (NIM_ADD/NIM_MODIFY/NIM_DELETE), right-click popup menu (Enable/Disable with check mark, Quit), double-click toggle, enabled state + pending command via window properties; `--tray-test` drives disable/enable/quit through WndProc and verifies state + window close.

CLI:
```
host-blood.exe --probe
host-blood.exe --dxgi-test
host-blood.exe --dxgi-capture-test
host-blood.exe --vdd-test
host-blood.exe --selftest-hevc [frames]
host-blood.exe --listen-test [pings]
host-blood.exe --listen-stream-test [seconds]
host-blood.exe --tray-test [seconds]
host-blood.exe --auto
```

Not ported yet: installer/packaging, end-to-end `--auto` verification with a real tablet + VDD enabled (tablet currently reports "Screen is off / asleep"), adaptive refresh rate, GPU zero-copy color conversion, periodic forced keyframes, full key/scroll parity with the Rust host.

## Build & smoke

```powershell
powershell -ExecutionPolicy Bypass -File host-blood\build.ps1   # blood test + build
powershell -ExecutionPolicy Bypass -File host-blood\smoke.ps1   # check + test + build + live CLI/client checks
host-blood\host-blood.exe --probe
```

Requires Blood 0.0.25+ (`%LOCALAPPDATA%\Programs\Blood`), clang/lld-link/Windows SDK.
