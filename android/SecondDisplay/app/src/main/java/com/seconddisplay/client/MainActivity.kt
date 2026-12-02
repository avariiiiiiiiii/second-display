package com.seconddisplay.client

import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.util.DisplayMetrics
import android.util.Log
import android.view.Gravity
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.Surface
import android.view.SurfaceHolder
import android.view.WindowManager
import android.widget.FrameLayout
import androidx.appcompat.app.AppCompatActivity

class MainActivity : AppCompatActivity() {

    private lateinit var root: FrameLayout
    private var videoView: AspectRatioSurfaceView? = null
    private var cursorView: CursorOverlayView? = null

    private var serverWidth = 0
    private var serverHeight = 0
    private var requestedRefreshRate = 60f

    private val nativeCallback = object : NativeClient.Callback {
        override fun onReady(width: Int, height: Int) {
            runOnUiThread { setupVideoView(width, height) }
        }

        override fun onCursor(
            visible: Boolean,
            x: Int,
            y: Int,
            width: Int,
            height: Int,
            bgra: ByteArray?
        ) {
            runOnUiThread {
                cursorView?.updateCursor(visible, x, y, width, height, bgra)
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val defaultHandler = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, throwable ->
            Log.e(TAG, "FATAL CRASH on thread ${thread.name}: ${throwable.message}", throwable)
            defaultHandler?.uncaughtException(thread, throwable)
        }

        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        requestedRefreshRate = requestBestDisplayMode()

        root = FrameLayout(this)
        root.setBackgroundColor(Color.BLACK)
        root.isFocusable = true
        root.isFocusableInTouchMode = true
        setContentView(root)
        root.requestFocus()

        startClient()
    }

    override fun onResume() {
        super.onResume()
        KeyForwarder.setActivityActive(true)
    }

    override fun onPause() {
        KeyForwarder.setActivityActive(false)
        super.onPause()
    }

    private fun startClient() {
        val metrics = DisplayMetrics()
        @Suppress("DEPRECATION")
        windowManager.defaultDisplay.getRealMetrics(metrics)
        val refreshRate = requestedRefreshRate.toInt().coerceAtLeast(30)

        KeyForwarder.setClientActive(true)
        NativeClient.nativeStart(
            metrics.widthPixels,
            metrics.heightPixels,
            metrics.densityDpi,
            refreshRate,
            nativeCallback
        )
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (forwardKeyEvent(event)) return true
        return super.dispatchKeyEvent(event)
    }

    override fun onKeyShortcut(keyCode: Int, event: KeyEvent): Boolean {
        if (!isForwardedKey(keyCode)) return super.onKeyShortcut(keyCode, event)

        val metaState = event.metaState
        forwardSyntheticKey(KeyEvent.ACTION_DOWN, keyCode, metaState, event.scanCode)
        forwardSyntheticKey(KeyEvent.ACTION_UP, keyCode, metaState, event.scanCode)
        return true
    }

    @Suppress("DEPRECATION")
    override fun onBackPressed() {
        forwardSyntheticKey(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_ESCAPE, 0)
        forwardSyntheticKey(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_ESCAPE, 0)
    }

    private fun forwardKeyEvent(event: KeyEvent): Boolean {
        if (!isForwardedKey(event.keyCode)) return false

        val action = when (event.action) {
            KeyEvent.ACTION_DOWN,
            KeyEvent.ACTION_UP -> event.action
            else -> return true
        }
        forwardSyntheticKey(action, event.keyCode, event.metaState, event.scanCode)
        return true
    }

    private fun forwardSyntheticKey(action: Int, keyCode: Int, metaState: Int, scanCode: Int = 0) {
        val forwardedKeyCode = if (keyCode == KeyEvent.KEYCODE_APP_SWITCH) KeyEvent.KEYCODE_TAB else keyCode
        val forwardedMetaState = if (keyCode == KeyEvent.KEYCODE_APP_SWITCH) {
            metaState or KeyEvent.META_ALT_ON
        } else {
            metaState
        }
        val wireAction: Byte = when (action) {
            KeyEvent.ACTION_DOWN -> 0
            KeyEvent.ACTION_UP -> 1
            else -> return
        }
        NativeClient.nativeSendKey(wireAction, forwardedKeyCode, forwardedMetaState, scanCode)
    }

    private fun isForwardedKey(keyCode: Int): Boolean = KeyForwarder.isForwardedKey(keyCode)

    private fun setupVideoView(w: Int, h: Int) {
        if (isFinishing || isDestroyed) return
        if (videoView != null && serverWidth == w && serverHeight == h) {
            return
        }
        serverWidth = w
        serverHeight = h

        val view = AspectRatioSurfaceView(this)
        val cursor = CursorOverlayView(this)
        view.setAspectRatio(w, h)
        cursor.setAspectRatio(w, h)
        val lp = FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.MATCH_PARENT,
            Gravity.CENTER
        )
        root.removeAllViews()
        root.addView(view, lp)
        root.addView(cursor, lp)
        cursor.bringToFront()
        videoView = view
        cursorView = cursor

        view.setOnTouchListener { v, event ->
            if (v.width == 0 || v.height == 0) return@setOnTouchListener true
            val action: Byte = when (event.actionMasked) {
                MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> 0
                MotionEvent.ACTION_MOVE -> 1
                MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> 2
                else -> return@setOnTouchListener true
            }
            val x = (event.x / v.width).coerceIn(0f, 1f)
            val y = (event.y / v.height).coerceIn(0f, 1f)
            NativeClient.nativeSendTouch(action, 0, x, y)
            true
        }

        view.holder.addCallback(object : SurfaceHolder.Callback {
            override fun surfaceCreated(holder: SurfaceHolder) {
                if (Build.VERSION.SDK_INT >= 30) {
                    holder.surface.setFrameRate(
                        requestedRefreshRate,
                        Surface.FRAME_RATE_COMPATIBILITY_FIXED_SOURCE
                    )
                }
                NativeClient.nativeSetSurface(holder.surface)
            }

            override fun surfaceChanged(holder: SurfaceHolder, f: Int, w2: Int, h2: Int) {}

            override fun surfaceDestroyed(holder: SurfaceHolder) {
                NativeClient.nativeSetSurface(null)
            }
        })
    }

    private fun requestBestDisplayMode(): Float {
        @Suppress("DEPRECATION")
        val display = windowManager.defaultDisplay
        val modes = display.supportedModes
        val validModes = modes.filter { it.physicalWidth > 0 && it.physicalHeight > 0 }
        // Prefer 60Hz (sufficient for 30-60fps stream without 144Hz battery/SurfaceFlinger overhead).
        val best = validModes.filter { it.refreshRate >= 59f }.minByOrNull { it.refreshRate }
            ?: validModes.maxByOrNull { it.refreshRate }
        val refresh = best?.refreshRate ?: display.refreshRate

        val attrs = window.attributes
        if (best != null) {
            attrs.preferredDisplayModeId = best.modeId
            attrs.preferredRefreshRate = best.refreshRate
        } else {
            attrs.preferredRefreshRate = refresh
        }
        window.attributes = attrs

        Log.i(TAG, "Requested display mode: ${best?.modeId ?: -1} @ ${refresh}Hz")
        return refresh
    }

    override fun onDestroy() {
        KeyForwarder.setActivityActive(false)
        KeyForwarder.setClientActive(false)
        NativeClient.nativeSetSurface(null)
        NativeClient.nativeStop()
        super.onDestroy()
    }

    companion object {
        private const val TAG = "SecondDisplay"
    }
}
