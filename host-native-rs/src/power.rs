//! Whether the host is allowed to work: keep the virtual display up and stream to the tablet.
//!
//! The state lives in `%LOCALAPPDATA%\SecondDisplay\enabled.flag` so it survives a restart
//! (the scheduled task restarts the host after a crash, and the user must not have to toggle it
//! back). The file is the single source of truth: the tray reads it on startup, so a host started
//! by the task behaves exactly like the one the user switched off in the tray.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct PowerState {
    enabled: AtomicBool,
}

impl PowerState {
    /// Reads the persisted state. A missing or broken flag file means "enabled" - the host must
    /// work out of the box.
    pub fn load() -> Self {
        let enabled = match fs::read_to_string(flag_path()) {
            Ok(text) => parse_flag(&text),
            Err(_) => true,
        };
        Self { enabled: AtomicBool::new(enabled) }
    }

    /// True when the host may stream and keep the virtual display up.
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    /// Switch the host on or off and persist the choice.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
        self.save();
    }

    fn save(&self) {
        let path = flag_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let text = if self.is_enabled() { "1" } else { "0" };
        if let Err(e) = fs::write(&path, text) {
            crate::logline!("[power] Cannot write {}: {e}", path.display());
        }
    }
}

/// Path of the flag file: `%LOCALAPPDATA%\SecondDisplay\enabled.flag`.
pub fn flag_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("SecondDisplay").join("enabled.flag")
}

/// The flag file holds "1" (enabled) or "0" (disabled). Anything else that is not an explicit
/// "off" marker counts as enabled, so a corrupted file never silently disables the host.
fn parse_flag(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return true;
    }
    match t {
        "0" => false,
        "1" => true,
        _ => !matches!(
            t.to_ascii_lowercase().as_str(),
            "off" | "false" | "disabled" | "no"
        ),
    }
}
