# host-blood — SecondDisplay host in Blood

Parallel port of the SecondDisplay host written in [Blood](https://blood-lang.org/) (0.0.25, pre-alpha).
Built side-by-side with the other hosts; the working hosts are untouched.

## Status (milestone 10, 2026-12-27)

Working and tested (`blood check` ok, `blood test` **24/24**, `blood build` ok, `smoke.ps1` **SMOKE OK**):
- Win32 FFI surface (kernel32/user32/shell32/psapi/ws2_32/advapi32) — mutex, priority, desktop bind, UAC check, monitor enumeration (active/primary flags);
- single-instance mutex `Global\SecondDisplayHost`, high priority, log `%LOCALAPPDATA%\SecondDisplay\host-blood.log` with `.prev` rotation;
- `enabled.flag` persistence;
- adb executable resolution, `adb devices` parsing, readiness shell probe + strict raw dumpsys parser (3 tests);
- wire protocol helpers: PING/READY/VIDEO/CURSOR packets, SCROLL float payload parsing, HEVC keyframe detection (5 tests);
- CLI `--probe`, `--version` (1.2.0), `--help` and options `--fps N|auto`, `--max-fps N`, `--bitrate N` (Mbps clamped 12..20);
  defaults are safe: adaptive fps capped at **30**, bitrate **12 Mbps**. In adaptive mode the fps target is the
  client's HELLO refresh rate clamped to `[min(15, max-fps), max-fps]` (e.g. HELLO 60 with defaults -> READY 60x30 -> 30 fps;
  `--fps 15` -> READY refresh 15; `--max-fps 60` with HELLO 60 -> 60 fps). Options module has 3 tests.
- TCP server skeleton (`net.blood`): ephemeral listen port, HELLO handshake with HELLO payload parsing (dimensions/density/refresh), READY, PING heartbeat every 2 s — verified live with a TCP client (`--listen-test`);
- VDD control helpers (`vdd.blood`): `pnputil /enable-device` / `/disable-device` for `ROOT\DISPLAY\0000` with PowerShell `Enable/Disable-PnpDevice` fallback, MTT phantom detection via `EnumDisplayDevicesA`, and detach via FFI `ChangeDisplaySettingsExA(CDS_DETACH)`; `--vdd-test` live;
- auto loop (`orchestrator.blood`, `--auto`): power flag gate -> adb devices -> readiness -> 2-poll debounce (tablet stable 2 polls; missing tablet 2 polls triggers VDD phantom detach/disable) -> detach phantom + enable VDD -> `adb reverse tcp:27315 tcp:<ephemeral>` -> launch client -> accept -> HELLO/READY -> live streaming session -> VDD disable on session close; polls tray commands while idle and during the session;
- **input parity (host-rs/host-zig port)**:
  - complete Android keycode -> (Windows VK, PS/2 set-1 scancode, extended flag) table (A-Z, 0-9, F1-F12, numpad, arrows, Home/End/Page/Insert/Delete, modifiers left/right, punctuation, numpad operators);
  - KEY (0x22) with optional `metaState` (u32) and evdev `scanCode` (u16): synthetic Shift/Alt/Ctrl/Meta modifiers are pressed for a chord and released on that key's key-up; unmapped codes fall back to the evdev scancode (main block and extended table);
  - SCROLL (0x21): deltaX/deltaY floats -> `MOUSEEVENTF_WHEEL` / `MOUSEEVENTF_HWHEEL` with `WHEEL_DELTA=120` notches;
  - TOUCH (0x20) maps into the actual captured monitor rect (dimensions/origin from capture state, clamped 0..1);
  - `SendInput` keyboard events carry scancode + `KEYEVENTF_SCANCODE` + `KEYEVENTF_EXTENDEDKEY` so games see them;
  - pressed-key state tracks physical keys by Android code; on disconnect `release_all_keys()` releases all held keys, synthetic modifiers and the left mouse button (no stuck keys/drag).
  Input module has 8 tests (mapping table, evdev fallback, meta mask, scancode/wheel packet layouts);
- COM layer via `@indirect`: `dxgi.blood` creates `IDXGIFactory1` and enumerates adapters (`--dxgi-test` -> 2 adapters);
- **DXGI Desktop Duplication capture works**: `--dxgi-capture-test` -> `EnumOutputs` -> `QI(IDXGIOutput1)` -> `DuplicateOutput` -> `D3D11CreateDevice` -> `AcquireNextFrame` -> staging `CopyResource`/`Map`; persistent `DxgiSession` selects MTT VDD monitor if present, otherwise primary active monitor, captures actual output dimensions, grabs frames (with access-lost re-duplication), and decodes cursor pointer/visibility + `GetFramePointerShape` BGRA (color/masked/mono) with `GetCursorInfo` Win32 fallback;
- CPU BGRA->NV12 conversion (`convert.blood`, BT.601 limited range, 2x2 box chroma, matching host-native-rs; slice + raw-pointer variants), 2 tests;
- **Media Foundation HEVC encoder (`hevc.blood`)**: `MFStartup`, `MFTEnumEx` hardware HEVC encoder with software/`MFT_ENUM_FLAG_ALL` fallback, `IMFActivate::ActivateObject`, async unlock + low-latency attributes, output HEVC media type (frame size/fps/avg bitrate from options), input NV12 type, `GetOutputStreamInfo`, QI `IMFMediaEventGenerator`, `ProcessMessage`/`GetEvent`/`ProcessInput`/`ProcessOutput`, `MFCreateMemoryBuffer`/`MFCreateSample`, Annex-B keyframe detection, clean shutdown/release. `--selftest-hevc 12`: hardware MFT (2 found), 12 frames, 14779 bytes, 1 keyframe, PTS 0..366663 us. Also QIs `ICodecAPI` and sets `AVEncMPVGOPSize` + `AVEncVideoForceKeyFrame`; 1 test for VARIANT packing;
- **live pipeline with periodic keyframe/recovery**: capture -> BGRA->NV12 -> HEVC -> VIDEO (0x10, PTS us + keyframe flag) packets, CURSOR (0x11, visible/x/y/w/h/BGRA) sent on change, PING (0x30) on a separate thread; sends serialized with a `std.sync.Mutex`; READY carries actual capture/encode dimensions and selected fps. Each new client/session opens a fresh encoder (first frame is an IDR). Periodic keyframe every 2 s via `ICodecAPI::SetValue(AVEncVideoForceKeyFrame)`, with a 1.5 s timeout fallback that recreates the encoder to force a fresh IDR; encoder stall watchdog 6 s; initial/rebuild open retries up to 3 attempts (200 ms apart); faults/timeouts recreate the encoder (up to retries) and only then mark `enc_fault`. `--listen-stream-test 5` live: `frames=107 bytes=3975852 keyframes=2 rebuilds=1 kf_forced=2 enc_fault=0 cap_err=0 enc_hr=0`; `--listen-stream-test 2 --fps 15 --bitrate 16`: READY 1920x1080@15, `frames=20 keyframes=1`;
- **tray icon (`tray.blood`)**: `@c_fn` WndProc exported and taken by `@c_symbol` CFn, `RegisterClassA`/`CreateWindowExA`/`GetMessageA`/`DispatchMessageA` message loop on a thread, `Shell_NotifyIconW` (NIM_ADD/NIM_MODIFY/NIM_DELETE), right-click popup menu (Enable/Disable with check mark, Quit), double-click toggle, enabled state + pending command via window properties; `--tray-test` drives disable/enable/quit through WndProc and verifies state + window close.

CLI:
```
host-blood.exe --probe
host-blood.exe --dxgi-test
host-blood.exe --dxgi-capture-test
host-blood.exe --vdd-test
host-blood.exe --selftest-hevc [frames]
host-blood.exe --listen-test [pings]
host-blood.exe --listen-stream-test [seconds] [--fps N|auto] [--max-fps N] [--bitrate N]
host-blood.exe --tray-test [seconds]
host-blood.exe --auto [--fps N|auto] [--max-fps N] [--bitrate N]
host-blood.exe --version
```

## Packaging / installer

- `installer/SecondDisplay-Blood.iss`: Inno Setup 6, RU/EN multilingual, `HostExeName=SecondDisplay.Host.Blood.exe`,
  `TaskName=SecondDisplayHostBlood`, autostart scheduled task, desktop icon, `-RegisterTask`, `-PushApk`,
  `-UnregisterTask -PurgeLogs` on uninstall, unique AppId `{5B8E2D41-9C7A-4F63-A1D4-7E2C9B6F3A85}`, [Run] passes `--auto`.
- `scripts/build-installers.ps1` now has **7 targets** (Asm, HolyC, CSharp, Rust, Native-Rust, Zig, Blood); default version **1.2.0**.
  Blood target locates the compiler at `%LOCALAPPDATA%\Programs\Blood\bin\blood.exe` or `blood.exe` on PATH, fails clearly if absent,
  builds `build\host-blood\SecondDisplay.Host.Blood.exe` via `blood build blood_host.main -o ...`, then compiles the installer.
- Built locally: `releases\SecondDisplay-Blood-Setup-1.2.0.exe` — **9,070,436 bytes (8.65 MB)**, RU/EN,
  SHA256 `cddc08d3849c22e0a8e2c3ea15e4269373315885fd0f9cdc574d6bd286a6d241`.
  Other `releases\SecondDisplay-*-Setup-1.1.0.exe` artifacts from the previous release were left as-is (not rebuilt);
  CI builds all 7 installers at 1.2.0.
- CI (`.github/workflows/ci.yml`): downloads Blood 0.0.25 Windows zip from `anomalyco/blood` v0.0.25, verifies SHA256
  `5a1b0c39c73243f5371d05e60f9f9880255f1d8e3b5069a86c4c77f4bf81b914`, extracts to `%LOCALAPPDATA%\Programs\Blood`,
  runs `blood check`, `blood test`, `blood build blood_host.main -o host-blood.exe` and `host-blood.exe --version`,
  then builds all seven 1.2.0 installers and uploads `seconddisplay-windows-1.2.0` artifacts.

## Remaining gaps / blocked

- **GPU zero-copy DXGI -> D3D11 VideoProcessor -> NV12 texture -> MFT (MFCreateDXGISurfaceBuffer)** is not implemented in Blood yet
  (too large for this pass); the working CPU path (staging map + `bgra_to_nv12_ptr` + memory input) is the default and untouched.
- End-to-end `--auto` against the real tablet/VDD is still unverified: the only device reports `Screen is off / asleep`;
  live tablet/VDD/scheduled tasks were deliberately not disturbed. `--auto` code path compiles and shares the same session/stream code as the live tests.
- Adaptive fps is chosen from HELLO refresh at session start (no mid-session CONFIG/CONFIG 0x30 packet; protocol phase 2).
- Intel hardware MFT accepts `ICodecAPI::SetValue(`AVEncVideoForceKeyFrame`/`AVEncMPVGOPSize)` with S_OK but did not emit a new IDR
  in the live test, so the periodic keyframe is currently guaranteed by the 1.5 s timeout encoder-recreate fallback
  (confirmed: `keyframes=2 rebuilds=1 kf_forced=2` over a 5 s session, no faults).

## Build & smoke

```powershell
powershell -ExecutionPolicy Bypass -File host-blood\build.ps1   # blood test + build
powershell -ExecutionPolicy Bypass -File host-blood\smoke.ps1   # check + test + build + live CLI/client checks
host-blood\host-blood.exe --probe
powershell -ExecutionPolicy Bypass -File scripts\build-installers.ps1 -Target Blood -Version 1.2.0
```

Requires Blood 0.0.25+ (`%LOCALAPPDATA%\Programs\Blood` or PATH), clang/lld-link/Windows SDK.

## Smoke results (2026-12-27, milestone 10)

- `blood check` — ok; `blood test` — **24/24**; `blood build blood_host.main -o host-blood.exe` — ok; `host-blood\smoke.ps1` — **SMOKE OK**.
- `--version`: `host-blood 1.2.0`.
- `--probe`: `monitors=2` (DISPLAY1/DISPLAY2), `admin=false`, `adb=adb.exe, devices=1` (192.168.31.211:5555: Screen is off / asleep), `power enabled=true`, desktop bind ok.
- `--dxgi-test`: `dxgi adapters=2`. `--dxgi-capture-test`: `capture hr=0 copy_hr=0 data=... pitch=7680 sum=0 1920x1080`.
- `--vdd-test`: `vdd phantoms=0 detached=0 vdd_instance=ROOT\DISPLAY\0000`.
- `--selftest-hevc 12`: `ok=true hw=true mft_count=2 frames=12 bytes=14779 keyframes=1 first_key_pts=0 last_pts=366663 faulted=false`.
- `--tray-test 1`: `ok=true disable_cmd=2 enabled_after_disable=0 enable_cmd=1 enabled_after_enable=1 quit_cmd=3 window_closed=true`.
- `--listen-test 2`: `READY=1920x1280@30 codec=2 pings=2`.
- `--listen-stream-test 5`: `ready=1920x1080@30 video=107 payloadBytes=3976815 keyframes=2 cursors=38 pings=2`, `rebuilds=1 kf_forced=2 enc_fault=0 cap_err=0 enc_hr=0`.
- `--listen-stream-test 2 --fps 15 --bitrate 16`: `ready=1920x1080@15 video=20 keyframes=1`, `rebuilds=0 kf_forced=1 enc_fault=0 cap_err=0`.
