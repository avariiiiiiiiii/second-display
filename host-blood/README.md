# host-blood — SecondDisplay host in Blood

Parallel port of the SecondDisplay host written in [Blood](https://blood-lang.org/) (0.0.25, pre-alpha).
Built side-by-side with the other hosts; the working host is untouched.

## Status (milestone 8, 2026-12-27)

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

- input module (`input.blood`): SendInput mouse/touch (virtual-desktop mapping) and keyboard VK events, Android→VK mapping for letters/digits/common keys, 3 tests.

Server loop now reads TOUCH (0x20) / KEY (0x22) packets and injects them via SendInput; PING heartbeats run on a separate thread using the raw Winsock socket handle.

Monitor enumeration via `EnumDisplayDevicesA` (`DisplayDeviceA` layout, cb=424) works: `--probe` lists active monitors and detects MTT/VDD.

- COM layer via `@indirect` ops works: `dxgi.blood` creates `IDXGIFactory1` via `CreateDXGIFactory1` and enumerates adapters (`--dxgi-test` → 2 adapters on this machine).
- **DXGI Desktop Duplication capture works**: `--dxgi-capture-test` → `EnumOutputs` → `QueryInterface(IDXGIOutput1)` → `DuplicateOutput` → `D3D11CreateDevice` (BGRA|VIDEO) → `AcquireNextFrame` → `QueryInterface(ID3D11Texture2D)` → staging texture → `CopyResource` → `Map(READ)` → checksum → `Unmap`/`ReleaseFrame`; live run: `hr=0 copy_hr=0 pitch=7680 sum=400057 1920x1080`.

- CPU BGRA→NV12 conversion (`convert.blood`, BT.601 limited range, 2x2 box chroma, like host-native-rs) with tests.

Not ported yet: Media Foundation HEVC encoder and the live capture→convert→encode→send loop, cursor packets, tray icon, VDD detach-phantom/debounce, installer.

## Build

```powershell
powershell -ExecutionPolicy Bypass -File host-blood\build.ps1
host-blood\host-blood.exe --probe
```

Requires Blood 0.0.25+ (`%LOCALAPPDATA%\Programs\Blood`), clang/lld-link/Windows SDK.
