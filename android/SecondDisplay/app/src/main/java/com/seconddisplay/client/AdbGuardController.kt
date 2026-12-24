package com.seconddisplay.client

import android.accessibilityservice.AccessibilityService
import android.content.Context
import android.content.pm.PackageManager
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Log
import android.view.accessibility.AccessibilityEvent
import android.view.accessibility.AccessibilityWindowInfo
import android.view.inputmethod.InputMethodManager
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * Android AccessibilityService adapter for [AdbGuardStateMachine].
 * Requires WRITE_SECURE_SETTINGS (granted via `adb shell pm grant com.seconddisplay.client android.permission.WRITE_SECURE_SETTINGS`).
 */
class AdbGuardController(
    private val service: AccessibilityService
) : AdbGuardHost {

    private val handler = Handler(Looper.getMainLooper())
    private var pendingRunnable: Runnable? = null
    private val stateMachine = AdbGuardStateMachine(this)

    fun onServiceConnected() {
        val current = getAdbEnabled()
        var probeResult = "untested"
        if (current == 0 || current == 1) {
            probeResult = try {
                val ok = Settings.Global.putInt(
                    service.contentResolver,
                    Settings.Global.ADB_ENABLED,
                    current
                )
                if (ok) "write_ok" else "write_false"
            } catch (t: Throwable) {
                "write_err:${t.javaClass.simpleName}:${t.message}"
            }
        }
        val msg = "Service connected; adb_enabled=$current; probe=$probeResult"
        Log.i(TAG, msg)
        saveStatus(msg)

        if (isTargetWindowPresent()) {
            stateMachine.onWindowsChanged()
        }
    }

    fun onAccessibilityEvent(event: AccessibilityEvent?) {
        if (event == null) return
        when (event.eventType) {
            AccessibilityEvent.TYPE_WINDOW_STATE_CHANGED -> {
                val pkg = event.packageName?.toString()
                stateMachine.onWindowStateChanged(pkg)
            }
            AccessibilityEvent.TYPE_WINDOWS_CHANGED -> {
                stateMachine.onWindowsChanged()
            }
        }
    }

    fun cancel() {
        stateMachine.cancel()
    }

    override fun getAdbEnabled(): Int {
        return try {
            Settings.Global.getInt(service.contentResolver, Settings.Global.ADB_ENABLED, -1)
        } catch (_: Throwable) {
            -1
        }
    }

    override fun setAdbEnabled(enable: Boolean, reason: String) {
        val target = if (enable) 1 else 0
        val current = getAdbEnabled()
        if (current == target) return

        try {
            val ok = Settings.Global.putInt(
                service.contentResolver,
                Settings.Global.ADB_ENABLED,
                target
            )
            val msg = "${if (ok) "OK" else "FAIL"} adb_enabled=$target ($reason)"
            Log.i(TAG, msg)
            saveStatus(msg)
        } catch (se: SecurityException) {
            val msg = "SecurityException setting adb_enabled=$target: ${se.message}"
            Log.e(TAG, msg, se)
            saveStatus(msg)
        } catch (t: Throwable) {
            val msg = "Error setting adb_enabled=$target: ${t.message}"
            Log.e(TAG, msg, t)
            saveStatus(msg)
        }
    }

    @Suppress("DEPRECATION")
    override fun isTargetWindowPresent(): Boolean {
        return try {
            val windows = service.windows ?: return false
            for (w in windows) {
                if (w == null || w.type != AccessibilityWindowInfo.TYPE_APPLICATION) continue
                val root = w.root ?: continue
                try {
                    val pkg = root.packageName?.toString()
                    if (pkg == stateMachine.targetPackage) {
                        return true
                    }
                } finally {
                    root.recycle()
                }
            }
            false
        } catch (_: Throwable) {
            false
        }
    }

    override fun isInputMethodPackage(pkg: String): Boolean {
        return try {
            val imm = service.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
                ?: return false
            imm.enabledInputMethodList.any { it.packageName == pkg }
        } catch (_: Throwable) {
            false
        }
    }

    override fun scheduleDelayed(delayMs: Long, action: () -> Unit) {
        cancelDelayed()
        val r = Runnable {
            pendingRunnable = null
            action()
        }
        pendingRunnable = r
        handler.postDelayed(r, delayMs)
    }

    override fun cancelDelayed() {
        pendingRunnable?.let {
            handler.removeCallbacks(it)
            pendingRunnable = null
        }
    }

    private fun saveStatus(msg: String) {
        val ts = SimpleDateFormat("HH:mm:ss", Locale.US).format(Date())
        val prefs = service.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        prefs.edit().putString(KEY_LAST_STATUS, "$ts $msg").apply()
    }

    companion object {
        private const val TAG = "SecondDisplayAdbGuard"
        private const val PREFS = "adb_guard_prefs"
        private const val KEY_LAST_STATUS = "last_status"

        fun getLastStatus(ctx: Context): String {
            return ctx.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
                .getString(KEY_LAST_STATUS, "No events yet") ?: "No events yet"
        }

        fun hasWriteSecureSettings(ctx: Context): Boolean {
            return ctx.checkSelfPermission("android.permission.WRITE_SECURE_SETTINGS") ==
                PackageManager.PERMISSION_GRANTED
        }
    }
}
