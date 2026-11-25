using System;
using System.IO;
using System.Threading;

namespace SecondDisplay.Host;

/// <summary>
/// Whether the host is allowed to work: keep the virtual display up and stream to the tablet.
/// </summary>
/// <remarks>
/// The state lives in <c>%LOCALAPPDATA%\SecondDisplay\enabled.flag</c> so it survives a restart
/// (the scheduled task restarts the host after a crash, and the user must not have to toggle it
/// back). The file is the single source of truth: the tray reads it on startup, so a host started
/// by the task behaves exactly like the one the user switched off in the tray.
/// </remarks>
public sealed class PowerState
{
    private const string FlagFileName = "enabled.flag";

    // 1 = enabled, 0 = disabled. An int (not a bool) so it can be read/written atomically.
    private int _enabled;

    public PowerState()
    {
        _enabled = Load() ? 1 : 0;
    }

    /// <summary>True when the host may stream and keep the virtual display up.</summary>
    public bool IsEnabled => Volatile.Read(ref _enabled) != 0;

    /// <summary>Switch the host on or off and persist the choice.</summary>
    public void SetEnabled(bool enabled)
    {
        Volatile.Write(ref _enabled, enabled ? 1 : 0);
        Save();
    }

    /// <summary>Path of the flag file (also used by the log to tell the user where it lives).</summary>
    public static string FlagPath => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "SecondDisplay",
        FlagFileName);

    private static bool Load()
    {
        try
        {
            string path = FlagPath;
            if (!File.Exists(path)) return true; // default: the host works out of the box
            string text = File.ReadAllText(path).Trim();
            if (text.Length == 0) return true;
            if (text == "0") return false;
            if (text == "1") return true;
            return !string.Equals(text, "off", StringComparison.OrdinalIgnoreCase)
                && !string.Equals(text, "false", StringComparison.OrdinalIgnoreCase)
                && !string.Equals(text, "disabled", StringComparison.OrdinalIgnoreCase);
        }
        catch
        {
            // A broken flag file must not disable the host silently.
            return true;
        }
    }

    private void Save()
    {
        try
        {
            string path = FlagPath;
            string? dir = Path.GetDirectoryName(path);
            if (!string.IsNullOrEmpty(dir)) Directory.CreateDirectory(dir);
            File.WriteAllText(path, IsEnabled ? "1" : "0");
        }
        catch (Exception ex)
        {
            Console.WriteLine($"[power] Cannot write {FlagPath}: {ex.Message}");
        }
    }
}
