package com.seconddisplay.client

interface AdbGuardHost {
    fun getAdbEnabled(): Int
    fun setAdbEnabled(enable: Boolean, reason: String)
    fun isTargetWindowPresent(): Boolean
    fun isInputMethodPackage(pkg: String): Boolean
    fun scheduleDelayed(delayMs: Long, action: () -> Unit)
    fun cancelDelayed()
}

/**
 * Pure state machine for ADB Guard: disables USB debugging while [targetPackage]
 * (Fortnite by default) is in the foreground, ignores system/OEM overlays and IMEs,
 * and re-enables USB debugging after [exitDebounceMs] once the target window is gone.
 */
class AdbGuardStateMachine(
    private val host: AdbGuardHost,
    val targetPackage: String = DEFAULT_TARGET_PACKAGE,
    private val exitDebounceMs: Long = DEFAULT_EXIT_DEBOUNCE_MS,
    private val ignoredPackages: Set<String> = DEFAULT_IGNORED_PACKAGES
) {
    private var inTargetApp = false

    fun onWindowStateChanged(packageName: String?) {
        if (packageName.isNullOrEmpty()) return

        if (targetPackage == packageName) {
            enterTargetApp("Window state: $packageName")
            return
        }

        if (!inTargetApp) return

        if (ignoredPackages.contains(packageName) || host.isInputMethodPackage(packageName)) {
            return
        }

        if (host.isTargetWindowPresent()) {
            return
        }

        scheduleEnableAdb("Left to $packageName")
    }

    fun onWindowsChanged() {
        if (host.isTargetWindowPresent()) {
            enterTargetApp("Windows changed: target visible")
        }
    }

    fun cancel() {
        host.cancelDelayed()
    }

    private fun enterTargetApp(reason: String) {
        host.cancelDelayed()
        if (!inTargetApp) {
            inTargetApp = true
            host.setAdbEnabled(false, reason)
        } else if (host.getAdbEnabled() == 1) {
            host.setAdbEnabled(false, "Re-enforced off: $reason")
        }
    }

    private fun scheduleEnableAdb(reason: String) {
        host.cancelDelayed()
        host.scheduleDelayed(exitDebounceMs) {
            if (host.isTargetWindowPresent()) {
                return@scheduleDelayed
            }
            inTargetApp = false
            host.setAdbEnabled(true, reason)
        }
    }

    companion object {
        const val DEFAULT_TARGET_PACKAGE = "com.epicgames.fortnite"
        const val DEFAULT_EXIT_DEBOUNCE_MS = 600L

        val DEFAULT_IGNORED_PACKAGES: Set<String> = setOf(
            "com.android.systemui",
            "android",
            "com.oplus.games",
            "com.nearme.gamecenter",
            "com.oplus.game.empowerment.folder",
            "com.coloros.floatassistant",
            "com.coloros.assistantscreen",
            "com.coloros.accessibilityassistant",
            "com.oplus.screenshot",
            "com.coloros.screenshot",
            "com.oplus.gesture",
            "com.oplus.exsystemservice",
            "com.google.android.permissioncontroller",
            "com.android.permissioncontroller"
        )
    }
}
