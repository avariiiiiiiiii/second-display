//! Parse Android power and window policy state reported through ADB.

#[derive(Debug, Clone)]
pub struct DeviceReadiness {
    pub ready: bool,
    pub reason: String,
}

impl DeviceReadiness {
    pub fn parse(output: &str) -> Self {
        let mut wakefulness = None;
        let mut screen_state = None;
        let mut keyguard_visible = None;
        for line in output.lines() {
            match line.trim().split_once('=') {
                Some(("mWakefulness", state)) => wakefulness = Some(state),
                Some(("screenState", state)) => screen_state = Some(state),
                Some(("showing" | "mIsShowing", "true")) => keyguard_visible = Some(true),
                Some(("showing" | "mIsShowing", "false")) if keyguard_visible.is_none() => {
                    keyguard_visible = Some(false);
                }
                _ => {}
            }
        }

        let (ready, reason) = match (wakefulness, screen_state, keyguard_visible) {
            (Some("Asleep" | "Dozing" | "Dreaming"), _, _)
            | (_, Some("SCREEN_STATE_OFF" | "SCREEN_STATE_TURNING_OFF"), _) => {
                (false, "Screen is off / asleep")
            }
            (_, _, Some(true)) => (false, "Device is locked"),
            (Some("Awake"), None | Some("SCREEN_STATE_ON"), Some(false)) => {
                (true, "Ready (unlocked)")
            }
            _ => (false, "Could not confirm screen and unlock state"),
        };
        Self { ready, reason: reason.into() }
    }

    /// True when the failure is just adb being slow/timing out, not a real device state.
    pub fn is_adb_transient(&self) -> bool {
        let r = self.reason.to_ascii_lowercase();
        r.contains("adb shell command failed") || r.contains("readiness check failed")
    }
}

#[cfg(test)]
mod tests {
    use super::DeviceReadiness;

    #[test]
    fn awake_oneplus_at_keyguard_is_not_ready() {
        let state = DeviceReadiness::parse(
            "  mWakefulness=Awake\r\n      showing=true\r\n      screenState=SCREEN_STATE_ON\r\n        mIsShowing=true\r\n",
        );
        assert!(!state.ready);
        assert_eq!(state.reason, "Device is locked");
    }

    #[test]
    fn screen_off_or_in_transition_blocks_start() {
        for output in [
            "mWakefulness=Asleep\nshowing=false",
            "mWakefulness=Awake\nshowing=false\nscreenState=SCREEN_STATE_OFF",
            "mWakefulness=Awake\nshowing=false\nscreenState=SCREEN_STATE_TURNING_ON",
        ] {
            assert!(!DeviceReadiness::parse(output).ready, "{output}");
        }
    }

    #[test]
    fn requires_explicit_unlock_state() {
        for output in [
            "mWakefulness=Awake\nscreenState=SCREEN_STATE_ON",
            "mWakefulness=Awake\nshowing=unknown",
            "mWakefulness=Awake\nmIsShowing=true\nshowing=false",
            "showing=false",
        ] {
            assert!(!DeviceReadiness::parse(output).ready, "{output}");
        }
        assert!(DeviceReadiness::parse(
            "mWakefulness=Awake\nshowing=false\nscreenState=SCREEN_STATE_ON\nmIsShowing=false"
        ).ready);
        assert!(DeviceReadiness::parse("mWakefulness=Awake\nmIsShowing=false").ready);
    }
}
