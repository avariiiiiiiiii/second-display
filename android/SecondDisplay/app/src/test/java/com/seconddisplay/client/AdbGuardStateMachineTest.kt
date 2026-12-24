package com.seconddisplay.client

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AdbGuardStateMachineTest {

    private class FakeHost(
        var adbState: Int = 1,
        var targetVisible: Boolean = false,
        val imePackages: MutableSet<String> = mutableSetOf("com.google.android.inputmethod.latin")
    ) : AdbGuardHost {
        val calls = mutableListOf<Pair<Boolean, String>>()
        var pendingDelayMs: Long? = null
        var pendingAction: (() -> Unit)? = null
        var cancelCount: Int = 0

        override fun getAdbEnabled(): Int = adbState

        override fun setAdbEnabled(enable: Boolean, reason: String) {
            calls.add(enable to reason)
            adbState = if (enable) 1 else 0
        }

        override fun isTargetWindowPresent(): Boolean = targetVisible

        override fun isInputMethodPackage(pkg: String): Boolean = imePackages.contains(pkg)

        override fun scheduleDelayed(delayMs: Long, action: () -> Unit) {
            pendingDelayMs = delayMs
            pendingAction = action
        }

        override fun cancelDelayed() {
            cancelCount++
            pendingDelayMs = null
            pendingAction = null
        }

        fun runPending() {
            val act = pendingAction
            pendingAction = null
            pendingDelayMs = null
            act?.invoke()
        }
    }

    @Test
    fun enteringFortniteDisablesAdb() {
        val host = FakeHost(adbState = 1, targetVisible = true)
        val sm = AdbGuardStateMachine(host)

        sm.onWindowStateChanged(AdbGuardStateMachine.DEFAULT_TARGET_PACKAGE)

        assertEquals(0, host.adbState)
        assertEquals(1, host.calls.size)
        assertFalse(host.calls[0].first)
    }

    @Test
    fun nonTargetEventsWhileNotInTargetDoNothing() {
        val host = FakeHost(adbState = 1)
        val sm = AdbGuardStateMachine(host)

        sm.onWindowStateChanged("com.android.launcher")
        sm.onWindowStateChanged("com.seconddisplay.client")

        assertEquals(1, host.adbState)
        assertTrue(host.calls.isEmpty())
        assertNull(host.pendingAction)
    }

    @Test
    fun leavingFortniteEnablesAdbAfterDebounce() {
        val host = FakeHost(adbState = 1, targetVisible = true)
        val sm = AdbGuardStateMachine(host)

        sm.onWindowStateChanged(AdbGuardStateMachine.DEFAULT_TARGET_PACKAGE)
        assertEquals(0, host.adbState)

        host.targetVisible = false
        sm.onWindowStateChanged("com.android.launcher")

        // Still disabled until debounce fires.
        assertEquals(0, host.adbState)
        assertEquals(AdbGuardStateMachine.DEFAULT_EXIT_DEBOUNCE_MS, host.pendingDelayMs)

        host.runPending()

        assertEquals(1, host.adbState)
        assertEquals(2, host.calls.size)
        assertTrue(host.calls[1].first)
    }

    @Test
    fun ignoredOverlaysAndImeDoNotReenableAdb() {
        val host = FakeHost(adbState = 1, targetVisible = false)
        val sm = AdbGuardStateMachine(host)

        sm.onWindowStateChanged(AdbGuardStateMachine.DEFAULT_TARGET_PACKAGE)
        sm.onWindowStateChanged("com.android.systemui")
        sm.onWindowStateChanged("com.oplus.games")
        sm.onWindowStateChanged("com.coloros.floatassistant")
        sm.onWindowStateChanged("com.google.android.inputmethod.latin")

        assertEquals(0, host.adbState)
        assertNull(host.pendingAction)
        assertEquals(1, host.calls.size)
    }

    @Test
    fun targetWindowStillVisiblePreventsReenableImmediatelyAndAfterDebounce() {
        val host = FakeHost(adbState = 1, targetVisible = true)
        val sm = AdbGuardStateMachine(host)

        sm.onWindowStateChanged(AdbGuardStateMachine.DEFAULT_TARGET_PACKAGE)
        // Other app window event while Fortnite window is still visible -> ignored.
        sm.onWindowStateChanged("com.android.chrome")
        assertNull(host.pendingAction)

        // Fortnite momentarily absent -> debounce scheduled, then returns before timer fires.
        host.targetVisible = false
        sm.onWindowStateChanged("com.android.chrome")
        assertTrue(host.pendingAction != null)

        host.targetVisible = true
        host.runPending()

        assertEquals(0, host.adbState)
        assertEquals(1, host.calls.size)
    }

    @Test
    fun returningToFortniteCancelsPendingAndReenforcesOff() {
        val host = FakeHost(adbState = 1, targetVisible = true)
        val sm = AdbGuardStateMachine(host)

        sm.onWindowStateChanged(AdbGuardStateMachine.DEFAULT_TARGET_PACKAGE)
        host.targetVisible = false
        sm.onWindowStateChanged("com.android.launcher")
        assertTrue(host.pendingAction != null)

        // Simulate someone manually turning ADB back on, then switching back to Fortnite.
        host.adbState = 1
        host.targetVisible = true
        sm.onWindowStateChanged(AdbGuardStateMachine.DEFAULT_TARGET_PACKAGE)

        assertNull(host.pendingAction)
        assertEquals(0, host.adbState)
        assertEquals(2, host.calls.size)
        assertFalse(host.calls[1].first)
    }

    @Test
    fun windowsChangedEntersTargetWhenVisible() {
        val host = FakeHost(adbState = 1, targetVisible = true)
        val sm = AdbGuardStateMachine(host)

        sm.onWindowsChanged()

        assertEquals(0, host.adbState)
        assertEquals(1, host.calls.size)
        assertFalse(host.calls[0].first)
    }

    @Test
    fun cancelClearsPendingEnable() {
        val host = FakeHost(adbState = 1, targetVisible = true)
        val sm = AdbGuardStateMachine(host)

        sm.onWindowStateChanged(AdbGuardStateMachine.DEFAULT_TARGET_PACKAGE)
        host.targetVisible = false
        sm.onWindowStateChanged("com.android.launcher")
        assertTrue(host.pendingAction != null)

        sm.cancel()

        assertNull(host.pendingAction)
    }
}
