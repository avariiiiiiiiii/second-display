using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;

namespace SecondDisplay.Host;

/// <summary>
/// System-tray icon for the host: it lets the user switch the host on/off and quit it without
/// killing the process from the task manager.
/// </summary>
/// <remarks>
/// Implemented directly on the shell API (Shell_NotifyIconW + a hidden message window) instead of
/// System.Windows.Forms.NotifyIcon: the host is a console/WinExe without a WinForms dependency,
/// and the raw approach keeps the tray identical across all host implementations (C#, Rust, asm,
/// HolyC, Zig), which all speak the same shell API.
/// </remarks>
internal sealed class TrayIcon : IDisposable
{
    private const int NIM_ADD = 0x00000000;
    private const int NIM_MODIFY = 0x00000001;
    private const int NIM_DELETE = 0x00000002;
    private const int NIM_SETVERSION = 0x00000004;

    private const int NIF_MESSAGE = 0x00000001;
    private const int NIF_ICON = 0x00000002;
    private const int NIF_TIP = 0x00000004;
    private const int NIF_INFO = 0x00000010;

    private const int WM_DESTROY = 0x0002;
    private const int WM_CLOSE = 0x0010;
    private const int WM_COMMAND = 0x0111;
    private const int WM_CONTEXTMENU = 0x007B;
    private const int WM_LBUTTONDBLCLK = 0x0203;
    private const int WM_RBUTTONUP = 0x0205;

    private const int TPM_RIGHTBUTTON = 0x0002;
    private const int TPM_RETURNCMD = 0x0100;
    private const int TPM_NONOTIFY = 0x0080;

    private const uint MF_STRING = 0x0000;
    private const uint MF_SEPARATOR = 0x0800;
    private const uint MF_CHECKED = 0x0008;

    private const int IMAGE_ICON = 1;
    private const int LR_LOADFROMFILE = 0x0010;
    private const int LR_DEFAULTSIZE = 0x0040;

    private const int NOTIFYICON_VERSION_4 = 4;

    private const int IDM_ENABLED = 1001;
    private const int IDM_DISABLED = 1002;
    private const int IDM_QUIT = 1003;

    /// The tray window is hidden, but it still has to be a popup window: a window without
    /// WS_POPUP cannot take the foreground, and Windows closes the popup menu right after
    /// it opens.
    private const uint WS_POPUP = 0x80000000;

    private const string WindowClass = "SecondDisplayHostTrayWindow";

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct NOTIFYICONDATAW
    {
        public int cbSize;
        public IntPtr hWnd;
        public uint uID;
        public uint uFlags;
        public uint uCallbackMessage;
        public IntPtr hIcon;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string szTip;
        public uint dwState;
        public uint dwStateMask;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string szInfo;
        public uint uVersion;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string szInfoTitle;
        public uint dwInfoFlags;
        public Guid guidItem;
        public IntPtr hBalloonIcon;
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct WNDCLASSEXW
    {
        public int cbSize;
        public uint style;
        public IntPtr lpfnWndProc;
        public int cbClsExtra;
        public int cbWndExtra;
        public IntPtr hInstance;
        public IntPtr hIcon;
        public IntPtr hCursor;
        public IntPtr hbrBackground;
        [MarshalAs(UnmanagedType.LPWStr)] public string? lpszMenuName;
        [MarshalAs(UnmanagedType.LPWStr)] public string lpszClassName;
        public IntPtr hIconSm;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct POINT
    {
        public int x;
        public int y;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MSG
    {
        public IntPtr hwnd;
        public uint message;
        public IntPtr wParam;
        public IntPtr lParam;
        public uint time;
        public POINT pt;
    }

    private delegate IntPtr WndProc(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern bool Shell_NotifyIconW(uint dwMessage, ref NOTIFYICONDATAW lpData);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern ushort RegisterClassExW(ref WNDCLASSEXW lpwcx);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr CreateWindowExW(
        uint dwExStyle, string lpClassName, string lpWindowName, uint dwStyle,
        int x, int y, int nWidth, int nHeight, IntPtr hWndParent, IntPtr hMenu,
        IntPtr hInstance, IntPtr lpParam);

    [DllImport("user32.dll")]
    private static extern IntPtr DefWindowProcW(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll")]
    private static extern bool DestroyWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern bool GetMessage(out MSG lpMsg, IntPtr hWnd, uint min, uint max);

    [DllImport("user32.dll")]
    private static extern bool TranslateMessage(ref MSG lpMsg);

    [DllImport("user32.dll")]
    private static extern IntPtr DispatchMessageW(ref MSG lpMsg);

    [DllImport("user32.dll")]
    private static extern bool PostQuitMessage(int nExitCode);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr LoadImageW(
        IntPtr hinst, string lpszName, uint uType, int cx, int cy, uint fuLoad);

    [DllImport("user32.dll")]
    private static extern bool DestroyIcon(IntPtr hIcon);

    [DllImport("user32.dll")]
    private static extern bool GetCursorPos(out POINT lpPoint);

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern IntPtr CreatePopupMenu();

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern bool AppendMenuW(IntPtr hMenu, uint uFlags, IntPtr uIDNewItem, string lpNewItem);

    [DllImport("user32.dll")]
    private static extern uint TrackPopupMenuEx(
        IntPtr hmenu, uint uFlags, int x, int y, IntPtr hwnd, IntPtr lptpm);

    [DllImport("user32.dll")]
    private static extern bool DestroyMenu(IntPtr hMenu);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr GetModuleHandleW(string? lpModuleName);

    [DllImport("kernel32.dll")]
    private static extern uint GetCurrentThreadId();

    private readonly PowerState _power;
    private readonly Action<bool> _onToggle;
    private readonly Action _onQuit;
    private readonly object _lock = new();

    // The delegate must be kept alive for as long as the window class is registered, otherwise
    // the marshaller collects it and the shell calls into freed memory.
    private WndProc? _wndProc;
    private IntPtr _window;
    private IntPtr _icon;
    private Thread? _thread;
    private volatile bool _running;
    private bool _disposed;

    /// <summary>Creates the tray icon handle; call <see cref="Start"/> to show it.</summary>
    public TrayIcon(PowerState power, Action<bool> onToggle, Action onQuit)
    {
        _power = power;
        _onToggle = onToggle;
        _onQuit = onQuit;
    }

    /// <summary>
    /// Adds the icon to the notification area and runs the message loop on a dedicated thread.
    /// </summary>
    public void Start()
    {
        _running = true;
        _thread = new Thread(MessageLoop) { IsBackground = true, Name = "TrayIcon" };
        _thread.Start();
    }

    /// <summary>Show a balloon with the current state (used after a toggle).</summary>
    public void Notify(string title, string message)
    {
        lock (_lock)
        {
            if (_window == IntPtr.Zero) return;
            var data = new NOTIFYICONDATAW
            {
                cbSize = Marshal.SizeOf<NOTIFYICONDATAW>(),
                hWnd = _window,
                uID = 1,
                uFlags = NIF_INFO,
                szInfo = message,
                szInfoTitle = title,
                dwInfoFlags = 0,
            };
            Shell_NotifyIconW(NIM_MODIFY, ref data);
        }
    }

    private void MessageLoop()
    {
        _wndProc = WndProcImpl;
        var wc = new WNDCLASSEXW
        {
            cbSize = Marshal.SizeOf<WNDCLASSEXW>(),
            lpfnWndProc = Marshal.GetFunctionPointerForDelegate(_wndProc),
            hInstance = GetModuleHandleW(null),
            lpszClassName = WindowClass,
        };
        RegisterClassExW(ref wc);

        _window = CreateWindowExW(
            0, WindowClass, "SecondDisplay", WS_POPUP,
            0, 0, 0, 0, IntPtr.Zero, IntPtr.Zero, wc.hInstance, IntPtr.Zero);

        if (_window == IntPtr.Zero)
        {
            Console.WriteLine("[tray] Cannot create the tray window - the tray icon is unavailable.");
            _running = false;
            return;
        }

        LoadIcon();
        AddIcon();

        MSG msg;
        while (_running && GetMessage(out msg, IntPtr.Zero, 0, 0))
        {
            TranslateMessage(ref msg);
            DispatchMessageW(ref msg);
        }
    }

    private IntPtr WndProcImpl(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam)
    {
        // The shell sends the callback message (WM_APP + 1) for every mouse/keyboard event.
        // With NOTIFYICON_VERSION_4 the low word of lParam carries the event and the high word
        // carries the icon id (see NOTIFYICONDATAW docs).
        const uint WM_TRAY_CALLBACK = 0x8000 + 1;
        if (msg == WM_TRAY_CALLBACK)
        {
            uint eventId = (uint)(lParam.ToInt64() & 0xFFFF);
            switch (eventId)
            {
                case WM_RBUTTONUP:
                case WM_CONTEXTMENU:
                    ShowContextMenu();
                    break;
                case WM_LBUTTONDBLCLK:
                    Toggle();
                    break;
            }
            return IntPtr.Zero;
        }

        if (msg == WM_COMMAND)
        {
            // Menu commands can also arrive as WM_COMMAND when the menu is not tracked with
            // TPM_RETURNCMD.
            int id = (int)(wParam.ToInt64() & 0xFFFF);
            HandleCommand(id);
            return IntPtr.Zero;
        }

        if (msg == WM_DESTROY)
        {
            PostQuitMessage(0);
            return IntPtr.Zero;
        }

        return DefWindowProcW(hWnd, msg, wParam, lParam);
    }

    private void LoadIcon()
    {
        string? iconPath = FindIconFile();
        if (iconPath == null)
        {
            Console.WriteLine("[tray] Icon file not found - using the default application icon.");
            return;
        }
        _icon = LoadImageW(IntPtr.Zero, iconPath, IMAGE_ICON, 0, 0, LR_LOADFROMFILE | LR_DEFAULTSIZE);
        if (_icon == IntPtr.Zero)
            Console.WriteLine($"[tray] Cannot load {iconPath} - using the default application icon.");
    }

    /// <summary>
    /// The icon ships next to the executable (the installer copies it there).
    /// </summary>
    private static string? FindIconFile()
    {
        try
        {
            string exeDir = AppContext.BaseDirectory;
            foreach (string name in new[] { "seconddisplay.ico", "SecondDisplay.ico" })
            {
                string path = Path.Combine(exeDir, name);
                if (File.Exists(path)) return path;
            }
        }
        catch
        {
            // Fall through: the default icon is fine.
        }
        return null;
    }

    private void AddIcon()
    {
        var data = BuildIconData();
        if (!Shell_NotifyIconW(NIM_ADD, ref data))
        {
            Console.WriteLine("[tray] Shell_NotifyIcon(NIM_ADD) failed.");
            return;
        }

        // Version 4 makes the callback deliver the event in the low word of lParam, which is what
        // WndProcImpl unpacks.
        var version = data;
        version.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, ref version);
    }

    private NOTIFYICONDATAW BuildIconData()
    {
        return new NOTIFYICONDATAW
        {
            cbSize = Marshal.SizeOf<NOTIFYICONDATAW>(),
            hWnd = _window,
            uID = 1,
            uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage = 0x8000 + 1,
            hIcon = _icon,
            szTip = TooltipText(),
        };
    }

    private string TooltipText() =>
        _power.IsEnabled
            ? "SecondDisplay: включено (второй дисплей активен)"
            : "SecondDisplay: выключено (второй дисплей отключён)";

    /// <summary>Refresh the tooltip and the check mark in the menu after a state change.</summary>
    public void Refresh()
    {
        lock (_lock)
        {
            if (_window == IntPtr.Zero) return;
            var data = BuildIconData();
            Shell_NotifyIconW(NIM_MODIFY, ref data);
        }
    }

    private void ShowContextMenu()
    {
        IntPtr menu = CreatePopupMenu();
        if (menu == IntPtr.Zero) return;
        try
        {
            bool enabled = _power.IsEnabled;
            AppendMenuW(menu, MF_STRING | (enabled ? MF_CHECKED : 0), (IntPtr)IDM_ENABLED,
                "Включить второй дисплей");
            AppendMenuW(menu, MF_STRING | (enabled ? 0u : MF_CHECKED), (IntPtr)IDM_DISABLED,
                "Отключить второй дисплей");
            AppendMenuW(menu, MF_SEPARATOR, IntPtr.Zero, string.Empty);
            AppendMenuW(menu, MF_STRING, (IntPtr)IDM_QUIT, "Выход");

            GetCursorPos(out POINT pt);
            SetForegroundWindow(_window);
            uint cmd = TrackPopupMenuEx(
                menu, TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                pt.x, pt.y, _window, IntPtr.Zero);

            HandleCommand((int)cmd);
        }
        finally
        {
            DestroyMenu(menu);
        }
    }

    private void HandleCommand(int id)
    {
        switch (id)
        {
            case IDM_ENABLED:
                SetPower(true);
                break;
            case IDM_DISABLED:
                SetPower(false);
                break;
            case IDM_QUIT:
                try { _onQuit(); }
                catch (Exception ex) { Console.WriteLine($"[tray] Quit failed: {ex.Message}"); }
                break;
        }
    }

    private void Toggle() => SetPower(!_power.IsEnabled);

    private void SetPower(bool enabled)
    {
        try
        {
            _onToggle(enabled);
        }
        catch (Exception ex)
        {
            Console.WriteLine($"[tray] Toggle failed: {ex.Message}");
        }
        Refresh();
    }

    public void Dispose()
    {
        if (_disposed) return;
        _disposed = true;
        _running = false;

        lock (_lock)
        {
            if (_window != IntPtr.Zero)
            {
                var data = new NOTIFYICONDATAW
                {
                    cbSize = Marshal.SizeOf<NOTIFYICONDATAW>(),
                    hWnd = _window,
                    uID = 1,
                };
                Shell_NotifyIconW(NIM_DELETE, ref data);
                DestroyWindow(_window);
                _window = IntPtr.Zero;
            }
            if (_icon != IntPtr.Zero)
            {
                DestroyIcon(_icon);
                _icon = IntPtr.Zero;
            }
        }
    }
}
