# Releases

Собранные артефакты проекта. **Бинарники в git не хранятся** (см. `.gitignore`) — они
публикуются через [GitHub Releases](https://github.com/avariiiiiiiiii/second-display/releases).
Эта папка — только локальная площадка для сборки перед публикацией.

## Что здесь лежит

| Файл / Папка | Что это |
|---|---|
| `SecondDisplay-Native-Rust-Setup-1.1.0.exe` | Единый мультиязычный установщик хоста на **Native Rust (0 зависимостей)** |
| `SecondDisplay-CSharp-Setup-1.1.0.exe` | Единый мультиязычный установщик хоста на **C# (.NET 8)** |
| `SecondDisplay-HolyC-Setup-1.1.0.exe`  | Единый мультиязычный установщик хоста на **HolyC** |
| `SecondDisplay-Asm-Setup-1.1.0.exe`    | Единый мультиязычный установщик хоста на **чистом Assembly (x64)** |
| `SecondDisplay-Rust-Setup-1.1.0.exe`   | Единый мультиязычный установщик хоста на **Rust** |
| `SecondDisplay-Zig-Setup-1.1.0.exe`    | Единый мультиязычный установщик хоста на **Zig** |
| `SecondDisplay-Blood-Setup-1.2.0.exe`  | Единый мультиязычный установщик хоста на **Blood (0.0.25+)** |
| `android/app-debug.apk`                | Android-клиент (debug APK, `client-rs` + встроенный ADB Guard) |

## Как собрать установщики (Windows)

Сборка всех 7 установщиков (или конкретного):

```powershell
# Собрать все 7 установщиков (версия по умолчанию 1.2.0):
powershell -ExecutionPolicy Bypass -File scripts\build-installers.ps1

# Либо собрать конкретный движок хоста:
powershell -ExecutionPolicy Bypass -File scripts\build-installers.ps1 -Target CSharp
powershell -ExecutionPolicy Bypass -File scripts\build-installers.ps1 -Target HolyC
powershell -ExecutionPolicy Bypass -File scripts\build-installers.ps1 -Target Asm
powershell -ExecutionPolicy Bypass -File scripts\build-installers.ps1 -Target Rust
powershell -ExecutionPolicy Bypass -File scripts\build-installers.ps1 -Target Native-Rust -Version 1.1.0
powershell -ExecutionPolicy Bypass -File scripts\build-installers.ps1 -Target Zig
powershell -ExecutionPolicy Bypass -File scripts\build-installers.ps1 -Target Blood -Version 1.2.0

# Только перепаковать без пересборки хоста:
powershell -ExecutionPolicy Bypass -File scripts\build-installers.ps1 -Target Zig -Version 1.1.0 -SkipHostBuild
```

Каждый установщик является **мультиязычным** (автоматически определяет системный язык Windows и предлагает выбор Русский / English), содержит встроенный сертификат драйвера VDD, Android APK и инструменты ADB.

Требования: Rust toolchain, Zig (для `-Target Zig`), JDK 17 + Android SDK + Gradle, Inno Setup 6
(`winget install JRSoftware.InnoSetup`). Пути ищутся автоматически; можно задать
`-SdkDir`, `-JavaHome`, `-GradleExe`, `-Iscc`.

Что делает установщик (`installer\SecondDisplay.iss` + `installer\seconddisplay-setup.ps1`):
- ставит хост в **`%ProgramFiles%\SecondDisplay (<Engine>)`** (x64);
- кладёт рядом **`platform-tools\adb.exe`** (хост предпочитает его adb из PATH);
- регистрирует автозапуск — задачу `SecondDisplayHost<Engine>` (`--auto`, при входе, `Highest`);
- **обязательно** ставит клиент на подключённый планшет: `adb install -r app-debug.apk`
  (если планшета нет — установщик предупредит и покажет команду для повторного запуска);
- хост пишет рантайм-лог в **`%LOCALAPPDATA%\SecondDisplay\host*.log`**, установщик — в
  `%LOCALAPPDATA%\SecondDisplay\install.log`.

## Как выложить релиз на GitHub

```powershell
git tag -a v0.1 -m "v0.1"
git push origin v0.1

gh release create v0.1 `
  "releases\host\SecondDisplay.Host.exe" `
  "releases\android\app-debug.apk" `
  --title "v0.1" `
  --notes-file releases\README.md
```

## Журнал релизов

### 1.2.0 — Blood host + установщик Blood (2026-12-27)

- Добавлен седьмой движок хоста — **Blood** (`host-blood/`, Blood 0.0.25, FFI/COM через `@indirect`).
  В хосте: полный паритет ввода (таблица Android keycode → VK + PS/2 set-1 scancode/extended, synthetic meta-модификаторы,
  fallback по evdev scancode, SCROLL 0x21, авто-отпускание всех клавиш/ЛКМ при отключении), периодический keyframe
  (ICodecAPI ForceKeyFrame + 1.5 с fallback-пересоздание энкодера, watchdog 6 с, ретраи открытия),
  опции `--fps N|auto`, `--max-fps N`, `--bitrate N` (12..20 Мбит/с, дефолт adaptive 30 fps / 12 Мбит/с).
- `installer/SecondDisplay-Blood.iss` (Inno Setup 6, RU/EN, `SecondDisplay.Host.Blood.exe`, задача `SecondDisplayHostBlood`,
  `-PushApk`, `-PurgeLogs`, уникальный AppId) и цель `Blood` в `scripts\build-installers.ps1` (7 установщиков, дефолт версии 1.2.0).
- Собран `releases\SecondDisplay-Blood-Setup-1.2.0.exe` — **9 070 436 байт (8,65 МБ)**, RU/EN,
  SHA256 `cddc08d3849c22e0a8e2c3ea15e4269373315885fd0f9cdc574d6bd286a6d241`.
  Остальные установщики в `releases\` остались версии **1.1.0** (не пересобирались локально); CI собирает все 7 в версии 1.2.0.
- CI (`.github/workflows/ci.yml`): установка Blood 0.0.25 (zip с GitHub, проверка SHA256
  `5a1b0c39c73243f5371d05e60f9f9880255f1d8e3b5069a86c4c77f4bf81b914`, распаковка в `%LOCALAPPDATA%\Programs\Blood`),
  шаг `blood check` / `blood test` / `blood build`, сборка всех 7 установщиков 1.2.0 и артефакт `seconddisplay-windows-1.2.0`.
- Проверки: `blood check` ok, `blood test` **24/24**, `blood build` ok, `host-blood\smoke.ps1` — **SMOKE OK**
  (`--listen-stream-test 5`: `frames=107 keyframes=2 rebuilds=1 kf_forced=2 enc_fault=0 cap_err=0`;
  `--listen-stream-test 2 --fps 15 --bitrate 16`: READY 1920x1080@15).
- Не сделано/заблокировано: GPU zero-copy DXGI→VPP→NV12→MFT (оставлен рабочий CPU-путь, задокументировано);
  end-to-end `--auto` с реальным планшетом (планшет рапортует «Screen is off / asleep»), VDD/задачи не трогались.

### v1.1.0 — 2026-12-27

- Версии выровнены на **1.1.0** (Cargo-пакеты обоих Rust-хостов, C# `Version`/манифест, Android `versionName=1.1.0`/`versionCode=2`, баннеры Zig/HolyC/asm, дефолт `build-installers.ps1`).
- Перехват необработанных исключений/паник в лог добавлен в **Zig**, **HolyC** и **asm** (итого во всех 6 движках).
- **HolyC** поддерживает `--fps 30|60|90|120` и `--bitrate 12..20` (как C#/Rust/Zig); в asm частота/битрейт пока фиксированные.
- Все 6 установщиков пересобраны в версии 1.1.0; Android APK — 1.1.0 (4 ABI); `SHA256SUMS` пересчитан.


### v1.0.0 — 2026-12-27

Первый публичный релиз установщиков всех **6 движков хоста** (Asm, C#, HolyC, Rust, Native Rust, Zig)
и Android-клиента. В GitHub Release прикреплены все шесть установщиков `.exe`, `app-debug.apk` и
`SHA256SUMS`.

Ключевое в этой версии:
- установщик **Zig** добавлен в общий конвейер (6/6), хост Zig переведён на GUI-подсистему, пишет
  лог `host-zig.log` с ротацией `.prev`, трей с `WS_POPUP`;
- parity-фиксы: `OpenDesktopA`/`SetThreadDesktop` во всех шести; программный HEVC-фоллбэк во всех
  шести; `--fps 30/60/90/120` и `--bitrate 12..20` (C#/Rust/Zig); эфемерный listen-порт +
  `adb reverse` во всех шести; старт adb без `kill-server`; UAC-`requireAdministrator`/RunAs
  во всех шести; memory watchdog (commit 8 ГБ + Working Set 300 МБ) во всех шести; `WS_POPUP` и
  остановка клиента из трея во всех шести; синглтон-мьютекс в asm; PING 2 с и stall-watchdog в asm;
  ротация логов `.prev` во всех шести; очистка логов при деинсталляции (`-PurgeLogs`);
- Android-клиент собран для **4 ABI** (`arm64-v8a`, `armeabi-v7a`, `x86`, `x86_64`), жёстко
  прописанный путь к NDK убран из `client-rs`;
- CI (GitHub Actions, windows-latest): тесты, сборка 6 хостов + APK + 6 установщиков.


### 2026-12-27 — установщик Zig добавлен в общий конвейер

- `installer\SecondDisplay-Zig.iss` + цель `Zig` в `scripts\build-installers.ps1`.
- Собран `releases\SecondDisplay-Zig-Setup-1.1.0.exe` (7,99 МБ, RU/EN, APK + ADB + иконка трея).
- Хост Zig переведён на GUI-подсистему (`--subsystem windows`) и пишет лог в
  `%LOCALAPPDATA%\SecondDisplay\host-zig.log`.

### v0.1 — 2026-09-19

Планшет как второй монитор по USB: виртуальный дисплей **MttVDD** → capture **DXGI Desktop
Duplication** → аппаратный **HEVC (Intel QuickSync)** → `adb reverse` → декод **MediaCodec** в
Surface. Тач/клавиатура планшета идут обратно и инъектятся как мышь/клавиши.

Что вошло:

- **Хост**
  - Гейт готовности больше **не требует MTP/PTP**: планшет в режиме «только adb» запускает стрим
    сразу (раньше хост ждал бесконечно).
  - **Heartbeat `PING`** каждые 2 с, пока нет видео — клиент переживает столл/пересоздание
    энкодера без реконнект-шторма.
  - Порог watchdog энкодера **6 → 12 с** (не убиваем «просто медленный» iGPU-энкодер).
  - Короткие таймауты `adb` (devices 3 с, shell 6 с, `reverse --remove` 3 с) и более быстрый
    рестарт adb-сервера.
- **Клиент**
  - Самовосстановление при зависании декодера (кадры идут, рендера нет) и при тихой смерти
    потока декодирования.
  - Устранён цикл реконнектов, который пересоздавал SurfaceView/кодек и давал мигание чёрным.

Артефакты: `releases/host/*` и `releases/android/app-debug.apk`.
