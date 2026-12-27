using System.Diagnostics;
using System.Runtime.InteropServices;
using SecondDisplay.Host;

// Attach to parent console if invoked from a command line; if launched headless (Task Scheduler,
// startup), AttachConsole fails silently and zero terminal window is opened.
[DllImport("kernel32.dll")]
static extern bool AttachConsole(int dwProcessId);
AttachConsole(-1);


// Make process per-monitor DPI aware so we capture the FULL screen resolution,
// not the DPI-virtualized one (otherwise only a corner of the screen is captured).
DpiHelper.EnablePerMonitorDpiAwareness();

// Run at High priority so the async HEVC MFT and the capture/encode loop are not starved when
// the machine is busy — observed: a concurrent rustc build pegging all cores to 100% stalled the
// encoder (ProcessOutput >1.7s) and starved adb, producing freezes/black frames.
try { System.Diagnostics.Process.GetCurrentProcess().PriorityClass = System.Diagnostics.ProcessPriorityClass.High; }
catch { /* not permitted — keep normal priority */ }

if (args.Length > 0 && args[0] == "--probe-d3d11")
{
    GpuProbe.Run(
        args.Length > 1 ? int.Parse(args[1]) : 1920,
        args.Length > 2 ? int.Parse(args[2]) : 1080);
    return;
}

if (args.Length > 0 && args[0] == "--selftest-gpu")
{
    DpiHelper.EnablePerMonitorDpiAwareness();
    GpuProbe.RunPipeline(
        args.Length > 1 ? int.Parse(args[1]) : -1,   // display index (-1 = primary)
        args.Length > 2 ? double.Parse(args[2]) : 5, // seconds
        args.Length > 3 ? args[3] : "selftest-gpu.h265",
        args.Length > 4 ? int.Parse(args[4]) : 60);  // encoder fps config
    return;
}

if (args.Length > 0 && args[0] == "--selftest-hevc")
{
    SelfTest.RunHevc(
        args.Length > 1 ? args[1] : "selftest.h265",
        args.Length > 3 ? int.Parse(args[2]) : 1920,
        args.Length > 3 ? int.Parse(args[3]) : 1080,
        args.Length > 4 ? int.Parse(args[4]) : 30);
    return;
}

bool isManual = args.Contains("--manual") || args.Contains("--display") || args.Contains("--region");
if (!isManual)
{
    // Acquire the single-instance guard BEFORE touching the log file, so a blocked second
    // instance never truncates the running instance's log.
    using var single = SingleInstance.TryAcquire();
    if (single == null) { Console.WriteLine("Another SecondDisplay host is already running."); return; }

    string logPath = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "SecondDisplay", "host.log");
    TeeTextWriter.Setup(logPath);

    var autoCts = new CancellationTokenSource();
    Console.CancelKeyPress += (_, e) => { e.Cancel = true; autoCts.Cancel(); };
    // Explicit Flush: the log writer is async, and the process may terminate right after this
    // handler returns, before the background writer thread gets a chance to run.
    AppDomain.CurrentDomain.UnhandledException += (_, e) =>
    {
        Console.WriteLine($"FATAL UNHANDLED: {e.ExceptionObject}");
        Console.Out.Flush();
    };

    var autoOpts = FpsOptions.FromArgs(args);
    var adb = new AdbController(GetArg(args, "--adb"));
    var vdd = new VddController();
    Console.WriteLine($"SecondDisplay Host — AUTO mode. adb={adb.AdbPath}");

    var orchestrator = new Orchestrator(autoOpts, adb, vdd);
    var power = new PowerState();
    orchestrator.SetEnabled(power.IsEnabled);
    MemoryWatchdog.Start(autoCts.Token);

    // Tray icon: switch the host on/off and quit it without killing the process.
    using var tray = new TrayIcon(power, enabled => orchestrator.SetEnabled(enabled), () => autoCts.Cancel());
    tray.Start();
    Console.WriteLine($"[tray] Tray icon ready (host is {(power.IsEnabled ? "enabled" : "disabled")}).");

    orchestrator.Run(autoCts.Token);
    return;
}

using var singleInstance = SingleInstance.TryAcquire();
if (singleInstance == null)
{
    Console.WriteLine("Another SecondDisplay host is already running.");
    return;
}

string manualLogPath = Path.Combine(
    Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
    "SecondDisplay", "host.log");
TeeTextWriter.Setup(manualLogPath);

Console.WriteLine("SecondDisplay Host v1.1.0");
Console.WriteLine("=================================================");

var opts = FpsOptions.FromArgs(args);

// Enumerate monitors so we can target the virtual display (not the primary).
var monitors = ScreenCapture.GetMonitors();
Console.WriteLine("Available monitors:");
foreach (var m in monitors)
    Console.WriteLine($"  [{m.Index}] {m.Device}  {m.Width}x{m.Height} @ ({m.X},{m.Y}){(m.Primary ? "  PRIMARY" : "")}");

// Pick capture target:
//   --display <index>   capture monitor by index from the list above
//   --region x,y,w,h    capture an explicit rectangle
// Default: the primary monitor.
int originX, originY, capW, capH;
string? captureDevice = null; // DXGI needs the monitor device name
string? regionArg = GetArg(args, "--region");
if (regionArg != null)
{
    var p = regionArg.Split(',');
    originX = int.Parse(p[0]); originY = int.Parse(p[1]); capW = int.Parse(p[2]); capH = int.Parse(p[3]);
}
else
{
    string? dispArg = GetArg(args, "--display");
    ScreenCapture.MonitorInfo target =
        dispArg != null && int.TryParse(dispArg, out var di) && di >= 0 && di < monitors.Count
            ? monitors[di]
            : (monitors.FirstOrDefault(m => m.Primary, monitors[0]));
    originX = target.X; originY = target.Y; capW = target.Width; capH = target.Height;
    captureDevice = target.Device;
    Console.WriteLine($"Capturing monitor [{target.Index}] {target.Device}");
}

var cts = new CancellationTokenSource();
Console.CancelKeyPress += (_, e) => { e.Cancel = true; cts.Cancel(); };

// Log any crash cause to the same output (native MF/D3D faults can otherwise vanish).
// Explicit Flush: the log writer is async, and the process may terminate right after this
// handler returns, before the background writer thread gets a chance to run.
AppDomain.CurrentDomain.UnhandledException += (_, e) =>
{
    Console.WriteLine($"FATAL UNHANDLED: {e.ExceptionObject}");
    Console.Out.Flush();
};

using var session = new StreamingSession(originX, originY, capW, capH, captureDevice, opts);
session.Run(cts.Token);

// "--key value" lookup over argv.
static string? GetArg(string[] a, string key)
{
    for (int i = 0; i < a.Length - 1; i++)
        if (a[i] == key) return a[i + 1];
    return null;
}

static class DpiHelper
{
    public static void EnablePerMonitorDpiAwareness()
    {
        try { SetProcessDpiAwarenessContext(new IntPtr(-4)); } // PER_MONITOR_AWARE_V2
        catch { /* older Windows — ignore */ }
    }

    [DllImport("user32.dll")]
    private static extern bool SetProcessDpiAwarenessContext(IntPtr value);
}

/// <summary>
/// Commit / Working Set watchdog (mirrors host-rs / host-native-rs): logs memory once a minute
/// and exits with code 1 when commit exceeds 8 GB or the Working Set exceeds 300 MB so the
/// scheduled task restarts the host clean.
/// </summary>
static class MemoryWatchdog
{
    private const ulong CommitLimitMb = 8000;
    private const ulong WorkingSetLimitMb = 300;

    public static void Start(CancellationToken ct)
    {
        Task.Run(async () =>
        {
            while (!ct.IsCancellationRequested)
            {
                try { await Task.Delay(60_000, ct); } catch { return; }
                if (!TryGetMemory(out ulong commitMb, out ulong wsMb)) continue;
                Console.WriteLine($"[mem] commit {commitMb} MB, working set {wsMb} MB");
                if (commitMb > CommitLimitMb || wsMb > WorkingSetLimitMb)
                {
                    Console.WriteLine($"Host memory limit exceeded (commit {commitMb} MB, working set {wsMb} MB) — exiting so the task restarts us clean");
                    Console.Out.Flush();
                    Environment.Exit(1);
                }
            }
        });
    }

    private static bool TryGetMemory(out ulong commitMb, out ulong wsMb)
    {
        commitMb = wsMb = 0;
        try
        {
            var c = new ProcessMemoryCounters { cb = (uint)Marshal.SizeOf<ProcessMemoryCounters>() };
            if (!GetProcessMemoryInfo(Process.GetCurrentProcess().Handle, ref c, c.cb)) return false;
            commitMb = (ulong)c.PagefileUsage / (1024 * 1024);
            wsMb = (ulong)c.WorkingSetSize / (1024 * 1024);
            return true;
        }
        catch { return false; }
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct ProcessMemoryCounters
    {
        public uint cb;
        public uint PageFaultCount;
        public UIntPtr PeakWorkingSetSize;
        public UIntPtr WorkingSetSize;
        public UIntPtr QuotaPeakPagedPoolUsage;
        public UIntPtr QuotaPagedPoolUsage;
        public UIntPtr QuotaPeakNonPagedPoolUsage;
        public UIntPtr QuotaNonPagedPoolUsage;
        public UIntPtr PagefileUsage;
        public UIntPtr PeakPagefileUsage;
    }

    [DllImport("psapi.dll", SetLastError = true)]
    private static extern bool GetProcessMemoryInfo(IntPtr hProcess, ref ProcessMemoryCounters counters, uint cb);
}
