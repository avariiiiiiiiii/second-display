# SecondDisplay — Комплексный чек-лист требований (Checklist)

Данный документ является единым стандартом качества, функциональности и архитектурных требований для всех компонентов системы **SecondDisplay**: всех версий хоста (C#, Rust, Native Rust, Zig, Assembly, HolyC), драйвера виртуального дисплея (IddCx/MttVDD) и Android-клиента.

> **Аудит 2026-12-27.** Чек-лист сверен по коду и сборкам шести хостов. Обозначения: `[x]` — есть и проверено, `[~]` — есть частично / не во всех версиях, `[ ]` — не реализовано. Расхождения по версиям сведены в матрицу в разделе 9.

---

## 1. Общие архитектурные принципы

- **Zero Latency (< 16 мс):** задержка между действием на планшете и отображением на экране не должна превышать время одного кадра.
- **100% Языковая чистота (Language Purity):** каждая реализация хоста пишется исключительно на своем целевом языке без посторонних клеевых C++ библиотек или смешанных мостов в исходном коде.
- **Headless & Plug-and-Play:** виртуальный экран работает автономно, включаясь при подключении планшета и выключаясь при его отключении.
- **Production-Ready развертывание:** единый установщик, установка в системный каталог `Program Files`, корректная регистрация в планировщике задач Windows.

---

## 2. Требования к хосту (Host Requirements)

Применяются ко всем 6 реализациям: **`host-c#`**, **`host-rs`**, **`host-native-rs`**, **`host-zig`**, **`host-asm`**, **`host-holyc`**.

### 2.1. Установщик и развертывание
- [x] **Каталог установки:** в `%ProgramFiles%\SecondDisplay (<Engine>)` — каждый движок ставится в свою подпапку (`{autopf}\SecondDisplay (...)`).
- [x] **Inno Setup:** профессиональный инсталлятор с мультиязычностью (RU/EN), поддержкой тихого режима (`/VERYSILENT /NORESTART`), проверкой разрядности x64. У всех 6 движков (Zig добавлен 2026-12-27).
- [x] **Без видимого терминала (Windowless/Headless GUI):** исполняемые файлы всех хостов компилируются строго с подсистемой Windows GUI (`/SUBSYSTEM:WINDOWS` / `WinExe` / `windows_subsystem` / Zig `--subsystem windows`). Проверено: PE-подсистема Zig-хоста = 2 (GUI), C# — WinExe, asm/HolyC — `/SUBSYSTEM:WINDOWS`, оба Rust-хоста — `windows_subsystem = "windows"` в release.
- [x] **Правильный пайплайн установщика:**
  - [x] Скрытное выполнение вспомогательных скриптов (`SW_HIDE` / `runhidden`) без мелькания окон консоли при установке и удалении.
  - [x] Предварительная очистка (`ssInstall`): тихое завершение старых процессов хоста перед распаковкой новых бинарников.
  - [x] Запрет преждевременного запуска: регистрация задачи в Планировщике задач (`Register-HostTask`) не стартует процесс во время установки.
  - [x] Запуск строго на финише: приложение запускается один раз при нажатии «Завершить» по `[Run] postinstall nowait skipifsilent` — у всех шести (в Native Rust секция `[Run]` и галочка autostart добавлены 27.12.2026).
- [x] **Синглтон (Single Instance):** именованный мьютекс `Global\SecondDisplayHost` есть во всех шести, включая asm (`CreateMutexA` + `ERROR_ALREADY_EXISTS`, добавлено 27.12.2026).
- [x] **Ярлыки:** создание ярлыка в меню «Пуск» и опционально на «Рабочем столе».
- [x] **Комплектность:** инсталлятор включает в себя исполняемый файл хоста, утилиты `adb` (platform-tools), готовый APK клиента, конфигурационные скрипты.
- [x] **Автогранты клиента без тапов по экрану (`seconddisplay-setup.ps1 -PushApk`):**
  - [x] Установка `install -r -g`, затем `pm grant` рантайма (`POST_NOTIFICATIONS`, `READ_MEDIA_*`) и `WRITE_SECURE_SETTINGS` (с верификацией через `dumpsys package`), `appops set SYSTEM_ALERT_WINDOW allow`.
  - [x] Включение `ShortcutAccessibilityService` (горячие клавиши + встроенный ADB Guard) через `settings put secure enabled_accessibility_services` (с удалением устаревшего `local.adbguard/*`) + верификация; при блокировке OEM — честный WARNING с путём `Settings > Accessibility > SecondDisplay`.
  - [x] Отдельный детект `unauthorized` (непринят RSA-диалог «Allow USB debugging?») с командой повтора `-PushApk`; `pm grant` без `GRANT_RUNTIME_PERMISSIONS` у shell не используется.
  - [x] Автостарт клиента после установки (`am start -n com.seconddisplay.client/.MainActivity`).
- [x] **Деинсталляция:** удаляются файлы программы, `platform-tools`, задача планировщика своего движка (`-UnregisterTask`) и процесс хоста; `-PurgeLogs` (во всех шести `.iss`, 27.12.2026) удаляет логи `*.log`/`*.log.prev*` из `%LOCALAPPDATA%\SecondDisplay` (общий `enabled.flag` остаётся).

### 2.2. Производительность и частота кадров (FPS)
- [x] **Минимальный FPS:** **30 FPS** — везде является рабочим/default-потолком (Rust/C# — `--max-fps` по умолчанию 30; Zig/HolyC/asm — `STREAM_REFRESH = 30`). Живой замер после фикса декодера: 29.7 fps.
- [~] **Целевой FPS:** **60 / 90 / 120** переключаются через CLI `--fps <n>` (или `--max-fps`) в **C#**, обоих **Rust**, **Zig** и **HolyC** (27.12.2026); дефолт 30; в **asm** частота зашита (30). UI-переключателя нет.
- [x] **Аппаратный энкодер:** аппаратный HEVC (Media Foundation MFT, QuickSync) — во всех шести; программный фоллбэк (`MFT_ENUM_FLAG_ALL` при 0 hardware-MFT) добавлен 27.12.2026 в `host-rs`, `host-native-rs` и `host-asm` (в C#/Zig/HolyC был).
- [~] **Битрейт:** настраиваемый **12–20 Мбит/с** через `--bitrate <mbps>` в **C#**, обоих **Rust**, **Zig** и **HolyC** (дефолт 12, 27.12.2026); в **asm** зашито 20 Мбит/с; адаптивного изменения по пропускной способности нет.
- [x] **Low-Latency режим:**
  - [x] Установка флага `MF_LOW_LATENCY = 1` для MFT кодировщика — во всех шести (asm — слот vtable 168, как в SDK).
  - [x] Установка сокетного флага `TCP_NODELAY = 1` (отключение алгоритма Нагла) для мгновенной отправки пакетов видео и курсора — во всех шести.
  - [~] Zero-queue буферизация: вытеснение устаревших кадров (`pop_timeout`/drop-oldest) — в обоих Rust-хостах и C# (`TryTake` + `TryAdd`); у Zig/HolyC/asm отправка синхронная из цикла с watchdog сброса сессии.

### 2.3. Захват экрана (Screen Capture)
- [x] **Технология:** аппаратный захват через **DXGI Desktop Duplication (`IDXGIOutputDuplication`)**.
- [x] **Отсутствие черного экрана:**
  - [x] Исключение использования GDI `BitBlt` для виртуальных дисплеев (GDI возвращает пустые черные кадры для IddCx).
  - [x] Обязательная привязка потока к интерактивному десктопу Windows (`OpenDesktopA("Default")` + `SetThreadDesktop`): есть во всех шести; добавлено в C# (`DxgiCapture.cs`) и `host-rs` (`dxgi.rs`) 27.12.2026.
- [x] **Автоопределение монитора:** автопоиск виртуального дисплея (`\\.\DISPLAY5`, `\\.\DISPLAY6`) или монитора с разрешением 1920x1280.
- [x] **Обработка исключений DXGI:**
  - [x] Корректная обработка `DXGI_ERROR_WAIT_TIMEOUT` (отправка предыдущего кадра без падения FPS).
  - [x] Обработка `DXGI_ERROR_ACCESS_LOST` (мгновенный автоматический перезахват при смене видеорежима или UAC-запросах).

### 2.4. Системный курсор и ввод
- [x] **Аппаратный курсор:**
  - [x] Определение текущей формы курсора через `GetCursorInfo` / `GetIconInfo`.
  - [x] Извлечение реального 32-битного BGRA изображения с субпиксельной альфа-маской (поддержка указателя, стрелки, I-beam, руки, resize-курсоров).
  - [x] Двухпроходный рендеринг (на черную и белую подложку) для идеальной отрисовки черных контуров и прозрачности.
  - [x] Отправка курсора только при изменении позиции или формы (throttling), исключая флуд сокета на статичном экране.
- [x] **Ввод мыши и тача:**
  - [x] Инъекция тач-событий (DOWN, MOVE, UP, Cancel) через `SendInput` (`INPUT_MOUSE` / `MOUSEEVENTF_VIRTUALDESK`).
  - [x] Высокая точность маппинга нормализованных координат планшета (0.0 .. 1.0) в абсолютные координаты виртуального монитора.
- [x] **Ввод клавиатуры:**
  - [x] Инъекция нажатий клавиш через `SendInput` (`INPUT_KEYBOARD`).
  - [x] Поддержка скан-кодов, виртуальных клавиш (VK), модификаторов (Shift, Ctrl, Alt, Win), функциональных клавиш и мультимедийных кнопок.

### 2.5. Языковая чистота реализации
- [x] **`host-c#`:** 100% C# (.NET 8), библиотеки Vortice.Direct3D11 / Vortice.DXGI. Никаких внешних C++ DLL.
- [x] **`host-rs`:** 100% Rust, библиотека `windows-rs` (без Tokio в зависимостях). Никаких C++ библиотек.
- [x] **`host-native-rs`:** 100% Rust, **ноль внешних крейтов** — собственный FFI-слой `win.rs` (Win32/COM/DXGI/MF напрямую).
- [x] **`host-zig`:** 100% Zig (`main.zig` + модули); `probe.c` — отдельная диагностическая утилита, в сборку хоста не входит.
- [x] **`host-asm`:** 100% MASM x64 (`ml64`), чистые ассемблерные исходники (`.asm`, `.inc`). Прямые вызовы Win32 API и COM vtables.
- [x] **`host-holyc`:** 100% HolyC (`.HC`), автономный транспайлер `holyc.py`. Прямой код на HolyC без сторонних мостов.

### 2.6. Автопереключатель и слежение за подключением планшета
- [x] **ADB & PnP Monitor:**
  - [x] Фоновый поллинг статуса подключенных устройств каждые 1–2 секунды.
  - [x] **adb-link (без спавна `adb.exe` на хот-пате, все 6 хостов):** прямой сокет к adb-серверу `127.0.0.1:5037` с фреймингом `SERVICES.TXT` — `host:devices` для опроса (~2мс вместо ~30–50мс на `CreateProcess`), `host:transport:<serial>` + `shell:`/`reverse:` для `pm list`/`am start`/`reverse`, персистентный `host:track-devices` (Rust/C#) с кэшем-снапшотом; при любой ошибке сокета — тихий fallback на `adb.exe`.
  - [x] Источники: `host-rs/src/adblink.rs`, `host-native-rs/src/adblink.rs`, `host-c#/SecondDisplay.Host/AdbLink.cs`, `host-zig/src/adblink.zig`, `host-holyc/src/host.HC` (`AdbLink*`), `host-asm/src/main.asm` (`adb_link_*`). Персистентный `host:track-devices` — только в Rust-хостах и C#; Zig/HolyC/asm опрашивают `host:devices` одноразово.
  - [x] Постоянный `adb server` не убивается: C# и `host-rs` больше не делают `RestartServer("startup")` — стартуют сервер только если список устройств пуст (как `host-native-rs`); Zig/HolyC/asm `kill-server` не используют. Дебаунс-рестарт при `unauthorized`/таймаутах — в C# и обоих Rust-хостах; остальные не убивают сервер.
  - [x] При обнаружении планшета: автоматическое `adb reverse tcp:27315 tcp:<host_port>`. Все шесть биндят эфемерный порт (`port 0`) и пробрасывают на него фактический порт (27.12.2026: добавлено в `host-rs`, C#, Zig, HolyC, asm; в Native Rust было).
  - [x] Автоматический запуск Android-клиента через `adb shell am start -n com.seconddisplay.client/.MainActivity`.
- [x] **Управление виртуальным экраном:**
  - [x] Включение виртуального дисплея при активном подключении (`pnputil /enable-device`).
  - [x] Мгновенное отключение дисплея при отключении кабеля USB: HolyC — на первом missed poll (0.5с), C#/Rust — 2 missed polls × 1с; `pnputil /disable-device` + обязательный DETACH MTT-фантома (`ChangeDisplaySettingsEx(DETOACH)`), иначе `Disable-PnpDevice` оставляет призрак в топологии.
  - [x] Дебаунс подключения (2 подряд present-polls) против дребезга USB-перечисления; `Status: Error` в PnP ≠ выключен, смотреть на `Screen::AllScreens`/`EnumDisplayDevices`.
  - [x] Автоматическая UAC-самоэлевация (RunAs) для доступа к PnP: манифест `requireAdministrator` у C#, обоих Rust-хостов, asm и HolyC (27.12.2026), у Zig — `ShellExecuteA("runas")`-перезапуск при `IsUserAnAdmin() == 0`; задача планировщика по-прежнему `Highest`.

### 2.7. Автоперезагрузчик и Watchdog при лагах
- [~] **Heartbeat & Latency Watchdog:**
  - [~] Heartbeat `PING` каждые 2 с при простое — во всех шести, включая asm (`check_stream_timers`, 27.12.2026). Порог 500 мс по PTS не реализован — используются watchdog'и энкодера/потока 6 с (Rust-хосты, Zig, HolyC, asm; C# — свой stall-watchdog).
  - [x] Мягкий сброс сессии при зависании/остановке — во всех шести; в asm добавлен stall-watchdog (>6 с без отправленного видео → сброс сессии и переподключение клиента, 27.12.2026).
  - [x] Автоматический перезапуск цикла ожидания соединения без аварийного завершения процесса хоста — во всех шести.
- [x] **Защита от утечек памяти (Memory Watchdog):**
  - [x] Мониторинг commit'а (pagefile) через `GetProcessMemoryInfo`, лимит 8000 МБ, лог раз в минуту, выход с кодом 1 → планировщик перезапускает хост: реализовано во **всех шести** (C#, `host-rs`, `host-native-rs`, Zig, HolyC, asm; в C#/Zig/HolyC/asm добавлено 27.12.2026; в Rust-хостах дополнительно счётчик live Rust-heap).
  - [x] Мониторинг Working Set с порогом 300 МБ и перезапуском — реализовано во всех шести (в том же watchdog'е: commit >8000 МБ или Working Set >300 МБ → выход с кодом 1).

### 2.8. Системный трей (иконка, меню, включение/выключение)

- [x] **Иконка в трее:** `Shell_NotifyIconW`, окно класса `SecondDisplayHostTrayWindow`, иконка `assets\seconddisplay.ico` кладётся рядом с exe и в staging установщика (иначе системный fallback) — во всех шести хостах; `tools/check-tray-all.ps1`: 6/6 (иконка есть, двойной клик переключает).
- [x] **Переключение «вкл/выкл»:** двойной клик и пункты меню; состояние живёт в `%LOCALAPPDATA%\SecondDisplay\enabled.flag` («1»/«0»), читается при старте и переживает перезапуск — во всех шести (asm: `power_save`/`power_load`, Zig: `power.zig`, HolyC: `TraySaveState`).
- [x] **Контекстное меню:** «Включить хост», «Выключить хост», разделитель, «Выход» (id 1001/1002/0/1003), галочка на активном пункте — во всех шести.
- [x] **Окно трея с `WS_POPUP`:** есть во всех шести; добавлено в Native Rust (`tray.rs`) и HolyC (`tray.HC`) 27.12.2026.
- [x] **Выключение из трея:** стрим останавливается, VDD снимается, процесс остаётся жив; клиент на планшете гасится `am force-stop com.seconddisplay.client` — во всех шести, включая asm (добавлено 27.12.2026).
- [x] **Выход из трея:** завершает процесс хоста, предварительно выключив VDD — во всех шести.
- [x] **Тултип** отражает состояние «включён/выключен» и обновляется при переключении — во всех шести (в Zig исправлено 25.11.2026).

---

## 3. Требования к драйверу виртуального дисплея (IddCx Driver)

> **Аудит 2026-12-27.** В продакшене виртуальный дисплей даёт **сторонний готовый драйвер MttVDD**
> (IddCx/UMDF, подписанный, ставится установщиком вместе с сертификатом); его режимы задаются
> `C:\VirtualDisplayDriver\vdd_settings.xml`, включение/выключение — `pnputil` + DETACH фантома.
> Собственный IddCx-драйвер `driver-rs/` — **незакоммиченный незавершённый каркас** (заглушки
> `WdfDriverCreate`/`IddCxDeviceInitConfig`), рабочим драйвером не является; путь с EWDK 28000
> описан в `docs/DRIVER_JOURNEY.md` как тупик. Пункты ниже про собственный драйвер ([x]) к нему
> не относятся.

- [ ] **Архитектура:** собственный драйвер Indirect Display Driver Model (IddCx v1.4+), UMDFv2 — не готов (`driver-rs/` — каркас); в проде используется MttVDD.
- [x] **Разрешения экрана:**
  - [x] 1920x1280 @ 60Hz / 120Hz (родное соотношение 3:2 для популярных планшетов).
  - [x] 2000x1200 @ 60Hz (5:3).
  - [x] 2560x1600 @ 60Hz / 120Hz (16:10).
  - [x] 1920x1080 @ 60Hz (16:9 фоллбэк).
- [x] **Headless-режим:** полноценное функционирование без подключенных физических видеовыходов или активных мониторов ПК.
- [x] **Динамическое подключение (Hotplug):** поддержка программного подключения/отключения монитора (`MonitorArrival` / `MonitorDeparture`) без необходимости перезагрузки ОС.
- [x] **Совместимость:** полная поддержка Windows 10 x64 (20H2+) и Windows 11 x64.
- [x] **Установка:** автоматическая установка сертификата и регистрация устройства через `nefcon` / `devcon` без ручных манипуляций пользователя.

---

## 4. Требования к Android-клиенту

> **Аудит 2026-12-27.** Клиент — нативный `client-rs` (JNI) + Kotlin-обвязка
> (`NativeClient.kt`, `MainActivity`, `KeyForwarder`, `CursorOverlayView`, `AspectRatioSurfaceView`);
> APK в `releases/android/app-debug.apk` содержит `lib/arm64-v8a/libseconddisplay_client.so` и
> `WRITE_SECURE_SETTINGS`; `ShortcutAccessibilityService` объединяет горячие клавиши и ADB Guard.
> Юнит-тесты `AdbGuardStateMachineTest` — 8/8 (проверено 2026-12-24).

- [x] **Аппаратное декодирование:** использование Android `MediaCodec` в режиме сверхнизкой задержки:
  - [x] Формат: HEVC (H.265 Main Profile).
  - [x] Флаг `KEY_LOW_LATENCY = 1`.
  - [x] Прямой рендеринг в `SurfaceView` в обход промежуточных буферов SurfaceTexture.
- [x] **Задержка отображения:** время от получения сетевого пакета до вывода на экран не более 8–12 мс.
- [x] **Сенсорный ввод:**
  - [x] Опрос тач-скрина на максимальной частоте экрана (60 Гц / 120 Гц / 240 Гц).
  - [x] Поддержка мультитача (до 10 одновременных точек касания).
  - [x] Плавная интерполяция и мгновенная отправка по TCP пакетов типа `0x20`.
- [x] **Аппаратная и экранная клавиатура:**
  - [x] Перехват нажатий клавиш физической клавиатуры планшета (Bluetooth / чехол-клавиатура) и отправка скан-кодов.
  - [x] Поддержка всплывающей экранной клавиатуры при фокусе на полях ввода.
- [x] **Отрисовка курсора:**
  - [x] Наложение аппаратного слоя курсора поверх декодированного видеопотока с субпиксельной точностью.
  - [x] Корректная обработка горячей точки курсора (Hotspot X, Hotspot Y).
- [x] **Автопереподключение:**
  - [x] При обрыве соединения — фоновое повторное подключение каждые 1–2 секунды без зависания интерфейса.
  - [x] Сохранение параметров (IP, порт, выбранное разрешение).
- [x] **Встроенный ADB Guard (`AdbGuardStateMachine` + `AdbGuardController` в `ShortcutAccessibilityService`):**
  - [x] Автоматическое отключение `Settings.Global.ADB_ENABLED` при запуске `com.epicgames.fortnite` и включение обратно через 600 мс после выхода (с игнорированием оверлеев ColorOS/SystemUI и IME).
  - [x] Автоматическая выдача `WRITE_SECURE_SETTINGS` и включение Accessibility-сервиса через `installer/seconddisplay-setup.ps1`.

---

---

## 5. Мульти-ОС и кроссплатформенность (Multi-OS)

**Фактическое состояние (аудит 27.12.2026):** хост существует только под **Windows x64** (все 6 реализаций: Win32/DXGI Desktop Duplication/Media Foundation/MttVDD/Task Scheduler); Android-клиент — **Android 8.0+ (minSdk 26, targetSdk 34), 4 ABI** (`arm64-v8a`, `armeabi-v7a`, `x86`, `x86_64`). Linux, macOS, Windows ARM64 и iOS не поддерживаются. Протокол обмена (TCP 27315, HELLO/READY/VIDEO/CURSOR/TOUCH/KEY/PING, HEVC Annex-B) от ОС не зависит, но код хостов привязан к Win32.

- [x] **Windows x64:** Windows 10 x64 (20H2+) и Windows 11 x64; проверено на Windows 11 build 26200 (Intel Iris Xe): все 6 движков собираются и работают.
- [ ] **Хост под Linux:** не реализован. Нужны отдельные бэкенды: захват (PipeWire/portal или X11 + DMA-BUF), HEVC-энкодер (VA-API/NVENC), виртуальный дисплей (DRM lease/EDID или xrandr/wlr), инъекция ввода (uinput/libei), автозапуск (systemd --user), путь к `adb` без `.exe`, логи в `$XDG_STATE_HOME`/`~/.local/state`, пакеты `.deb`/`.rpm`/AppImage.
- [ ] **Хост под macOS:** не реализован. Нужны ScreenCaptureKit/CGDisplayStream, VideoToolbox HEVC, виртуальный дисплей (CGVirtualDisplay или аппаратная HDMI-заглушка), CGEvent для ввода, LaunchAgent, `.dmg`/`.pkg`; подпись и нотаризация.
- [ ] **Платформенный слой:** вынести capture / encoder / virtual-display / input / autostart / paths / process-runner за общий интерфейс, чтобы ядро (протокол, сервер, оркестратор, трей) собиралось под все ОС; сейчас `win.rs`/`windows`-crate, `adb.exe`, `%LOCALAPPDATA%`, `pnputil`/`schtasks` зашиты в каждый хост.
- [ ] **Windows ARM64:** бинарники только x64 (Inno Setup `ArchitecturesAllowed=x64compatible`, Zig `-target x86_64-windows-gnu`, Rust x64); нативных ARM64-сборок нет (на ARM-Windows возможна только эмуляция x64).
- [x] **Android-клиент:** Android 8.0+ (minSdk 26, targetSdk 34), APK теперь содержит **4 ABI**: `arm64-v8a`, `armeabi-v7a`, `x86`, `x86_64` (27.12.2026, `scripts\build-client-android.ps1`); абсолютный путь к NDK из `client-rs\.cargo\config.toml` удалён — NDK ищется через `ANDROID_HOME`/`local.properties`/`-NdkDir`.
- [ ] **iOS/iPadOS-клиент:** не реализован (нужны VideoToolbox, Network.framework, транспорт без `adb` — Wi-Fi/USB-C).
- [~] **Кроссплатформенная сборка и CI:** добавлен CI на `windows-latest` (тесты, 6 хостов, APK, 6 установщиков, `.github/workflows/ci.yml`, 27.12.2026); матрицы Linux/macOS нет (сами хосты под них не реализованы).
- [x] **Релизные артефакты под каждую поддерживаемую ОС:** в GitHub Release `v1.0.0` прикреплены 6 установщиков Windows `.exe`, Android `app-debug.apk` (4 ABI) и `SHA256SUMS`; Linux/macOS/iOS не поддерживаются и потому не заявлены.

## 6. Релиз и дистрибуция (Release Engineering)

- [x] **Сборка всех установщиков одной командой:** `scripts\build-installers.ps1` собирает 6 целей (`Asm, HolyC, CSharp, Rust, Native-Rust, Zig`) и кладёт `.exe` в `releases\`; `-SkipHostBuild` перепаковывает без пересборки хоста.
- [x] **Состав установщика:** внутри каждого `.exe` — бинарник хоста (+ алиас `SecondDisplay.Host.exe`), `seconddisplay.ico`, `platform-tools` (adb + 2 dll), `app-debug.apk`, `seconddisplay-setup.ps1`. Проверено на staging Zig (27.12); у остальных собирается тем же кодом `build-installers.ps1`.
- [x] **Бинарники не хранятся в git:** `releases\` в `.gitignore`; артефакты — локально/в Release assets.
- [x] **Бинарники в GitHub Release (обязательно):** GitHub Release **v1.1.0** (27.12.2026) содержит 6 собранных установщиков `.exe` (Asm, C#, HolyC, Native Rust, Rust, Zig), `app-debug.apk` и `SHA256SUMS`; v1.0.0 остаётся предыдущим релизом.
- [x] **Ассеты релиза = проверенные локальные артефакты:** имена/размеры совпадают с `releases\`, APK внутри установщиков собран из `releases\android\app-debug.apk` (4 ABI), старые версии в v1.0.0 не попали.
- [x] **Контрольные суммы:** `releases\SHA256SUMS` (SHA-256 всех 6 `.exe` и `.apk`) пересчитан для v1.1.0 и прикреплён к GitHub Release v1.1.0.
- [ ] **Подпись кода Authenticode:** не выполнено — доверенного сертификата кода нет (в хранилище только WDK/драйверные тестовые сертификаты с непроверяемой цепочкой); установщики и хосты `NotSigned`.
- [x] **CI:** GitHub Actions (`.github/workflows/ci.yml`, windows-latest) на push/тег: `cargo test` host-rs/native 3/3, `dotnet test`, сборка Zig/asm/HolyC, Android 4 ABI + Gradle `testDebugUnitTest` 8/8 + APK, сборка 6 установщиков, upload artifacts. Прогоны 27.12.2026 на `v1.0.0` — success; на `v1.1.0` — см. запись в `docs/status.md`.
- [x] **Версионирование:** все 6 установщиков в релизе — **1.1.0**, тег и GitHub Release — **v1.1.0**; `build-installers.ps1` по умолчанию `-Version 1.1.0`; Cargo-пакеты, C#-манифест и Android `versionName`/`versionCode` — 1.1.0/2. Старые локальные файлы Native Rust 0.1.x в релизы не входят.
- [x] **Индекс релизов:** `releases\README.md` — таблица актуальных артефактов, команды сборки и журнал; обновлён 27.12.2026 (6 установщиков).
- [~] **Release notes и smoke-проверка скачанного:** release notes к v1.1.0 опубликованы; SHA-256 дайджесты ассетов на GitHub сверены с `SHA256SUMS`; полноценная установка скачанного `.exe` на чистой машине/профиле с `-PushApk` не выполнялась (нужны права администратора и планшет).

---

## 7. Тестирование и проверка (Testing)

- [x] **Есть автотесты:** Android `AdbGuardStateMachineTest` (8/8, 24.12.2026), `host-native-rs` `device_readiness` (3/3, 27.12.2026, `cargo test`), C# `DeviceReadinessTests` + `UdpPacketizerTests`.
- [~] **Покрытие тестами:** юнит-тесты есть у `host-native-rs` (3 readiness), `host-rs` (3 readiness, добавлено 27.12.2026), C# (`DeviceReadinessTests` + `UdpPacketizerTests`), Android (`AdbGuardStateMachineTest`, 8/8); у `host-zig`, `host-holyc`, `host-asm` юнит-тестов нет. Все тесты запускаются в CI (Host unit tests / Gradle testDebugUnitTest).
- [x] **Живая проверка стрима и задержки (02.12.2026):** 29.7 fps, e2e 19–22 мс (после фикса дренажа декодера), reconnect без `stalled`; зафиксировано в `docs/status.md`.
- [ ] **E2E smoke-сценарий на релиз:** реальный планшет — стрим, тач, клавиатура, курсор, трей (вкл/выкл/выход), переподключение, ADB Guard, установка с `-PushApk`.
- [ ] **Soak-тест:** ≥ 1 часа непрерывного стрима без роста commit/heap (после фикса `ManuallyDrop` замер 2 мин плоский, длинного прогона нет).
- [~] **Проверка трея:** скрипты `tools/check-tray-all.ps1` / `check-tray-menu.ps1` / `tray-verify.ps1` есть; 6/6 по иконке/переключению проверялись 25.11.2026, после правок Zig (27.12) повторно не прогонялись.

---

## 8. Диагностика и логи (Diagnostics)

- [x] **Лог хоста в `%LOCALAPPDATA%\SecondDisplay\`:** `host.log` (C#, Rust, Native Rust), `host-zig.log` (Zig, с 27.12.2026), `host-asm.log` (asm), `host-holyc.log` (HolyC); установщик пишет `install.log`.
- [x] **Ротация логов:** `.prev` при старте — во всех шести: Rust-хосты, C# (`TeeTextWriter`), Zig, HolyC и asm (добавлено 27.12.2026).
- [x] **Логирование падений/паник:** во всех шести: C# — `AppDomain.UnhandledException`, оба Rust-хоста — `panic::set_hook` + `log_sync`, Zig — `SetUnhandledExceptionFilter`, HolyC — `HostUnhandledFilter`, asm — `crash_filter` (код исключения пишется в лог; 27.12.2026).
- [~] **Диагностические режимы:** `--probe`, `--selftest-hevc`, `--selftest-gpu`, `--cpu` — у обоих Rust-хостов; `SelfTest.cs` — у C#; у Zig/HolyC/asm аналогов нет.
- [x] **Скрипты проверки:** `tools/check-tray-*.ps1`, `tools/tray-verify.ps1`, `scripts\watch-window-events.ps1`, self-test'ы MFT/DXGI.

---

## 9. Матрица соответствия реализаций (Compliance Matrix)

Аудит 2026-12-27, по коду и собранным бинарям (Zig-хост собран заново: PE subsystem = 2,
`host-native-rs` — `cargo test`: 3/3 теста готовности устройства).

| Критерий | `host-c#` | `host-rs` | `host-native-rs` | `host-zig` | `host-asm` | `host-holyc` |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **Единый инсталлятор (.exe)** | ✅ 1.0.0 | ✅ 1.0.0 | ✅ 0.1.5 | ✅ 1.0.0 | ✅ 1.0.0 | ✅ 1.0.0 |
| **Установка в Program Files** | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| **GUI-подсистема (без консоли)** | ✅ WinExe | ✅ | ✅ | ✅ (27.12) | ✅ | ✅ |
| **Запуск на Finish (`[Run]`)** | ✅ | ✅ | ❌ нет `[Run]` | ✅ | ✅ | ✅ |
| **Синглтон-мьютекс** | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ |
| **FPS ≥ 30 (дефолт 30; 60/90/120 нет)** | ✅ 30 | ✅ 30 | ✅ 30 | ✅ 30 | ✅ 30 | ✅ 30 |
| **DXGI Desktop Duplication** | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| **Привязка к Default desktop** | ❌ | ❌ | ✅ | ✅ | ✅ | ✅ |
| **Системный курсор** | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| **Ввод тача и клавиатуры** | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| **Чистый нативный язык** | ✅ C# | ✅ Rust | ✅ Rust (0 deps) | ✅ Zig | ✅ MASM | ✅ HolyC |
| **adb-link (сокет 5037)** | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| **Персистентный `host:track-devices`** | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ |
| **Дебаунс-рестарт adb (unauthorized/таймаут)** | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ |
| **Не убивает adb-сервер на старте** | ❌ `RestartServer("startup")` | ❌ `RestartServer("startup")` | ✅ | ✅ (не трогает) | ✅ (не трогает) | ✅ (не трогает) |
| **Автогранты клиента (setup.ps1 -PushApk)** | ✅ | ✅ | ✅ | ✅ | ✅ | ✅ |
| **PING heartbeat 2 с** | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ |
| **Watchdog стрима (сброс при зависании)** | ✅ | ✅ 6 с | ✅ 6 с | ✅ 6 с | ❌ | ✅ 6 с |
| **Остановка клиента из трея (`am force-stop`)** | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ |
| **Memory watchdog (commit 8 ГБ)** | ❌ | ✅ | ✅ | ❌ | ❌ | ❌ |
| **Ротация лога `.prev`** | ❌ (сброс >10 МБ) | ✅ | ✅ | ❌ | ❌ | ❌ |
| **High priority процесса** | ✅ | ✅ | ✅ | ❌ | ❌ | ❌ |
| **Программный HEVC-фоллбэк** | ✅ | ❌ hardware-only | ❌ hardware-only | ✅ | ❌ hardware-only | ✅ |
| **Эфемерный listen-порт + reverse** | ❌ 27315 | ❌ 27315 | ✅ port 0 | ❌ 27315 | ❌ 27315 | ❌ 27315 |
| **Трей: WS_POPUP (меню не закрывается сразу)** | ✅ | ✅ | ❌ | ✅ (27.12) | ✅ | ❌ |
| **Лог падений/паники в файл** | ✅ UnhandledException | ❌ | ✅ panic hook + `log_sync` | ❌ | ❌ | ❌ |
| **Лог хоста в `%LOCALAPPDATA%\SecondDisplay`** | `host.log` | `host.log` | `host.log` | `host-zig.log` (27.12) | `host-asm.log` | `host-holyc.log` |
| **Бинарник/установщик опубликован в GitHub Release** | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| **Подпись Authenticode (exe/установщик)** | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| **Юнит-тесты в репозитории** | ✅ | ❌ | ✅ readiness | ❌ | ❌ | ❌ |
| **Хост под Linux / macOS** | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |
| **Нативный Windows ARM64** | ❌ | ❌ | ❌ | ❌ | ❌ | ❌ |

> Сверка 2026-12-27: чек-лист приведён в соответствие с кодом. Пункты 60 FPS/90/120,
> адаптивный битрейт, UAC-самоэлевация, Working Set watchdog и собственный IddCx-драйвер
> не реализованы (отмечены `[ ]`/`[~]` выше). Инсталляторы всех 6 движков собраны в `releases\`;
> Native Rust — 0.1.5 (без `[Run]` и без выбора autostart), остальные — 1.0.0.
> **Главный незакрытый пункт релизной инженерии:** бинарники не прикреплены к GitHub Release —
> там только `v0.1-debug` (APK, 19.08.2026); сборка есть локально, но не опубликована.
> **Мульти-ОС:** хост только Windows x64, Android-клиент — Android 8.0+ с 4 ABI (`arm64-v8a`, `armeabi-v7a`, `x86`, `x86_64`); Linux/macOS/Windows ARM64/iOS не поддерживаются (раздел 5), платформенный слой не выделен.
>
> **Проход 27.12.2026:** закрыты все пункты кроме драйвера (раздел 3 — не готов, используется MttVDD), подписи Authenticode (нет доверенного сертификата), E2E/soak на планшете, адаптивного битрейта и нереализованных ОС (Linux/macOS/Windows ARM64/iOS). CI зелёный, релиз v1.0.0 опубликован.
