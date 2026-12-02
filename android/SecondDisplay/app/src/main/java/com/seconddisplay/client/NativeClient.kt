package com.seconddisplay.client

import android.view.Surface

/**
 * JNI bridge to the pure native Rust client (`libseconddisplay_client.so`).
 * Zero Java socket/decoding overhead, direct AMediaCodec -> ANativeWindow pipeline.
 */
object NativeClient {
    init {
        System.loadLibrary("seconddisplay_client")
    }

    interface Callback {
        fun onReady(width: Int, height: Int)
        fun onCursor(visible: Boolean, x: Int, y: Int, width: Int, height: Int, bgra: ByteArray?)
    }

    external fun nativeSetSurface(surface: Surface?)
    external fun nativeStart(width: Int, height: Int, density: Int, refresh: Int, callback: Callback)
    external fun nativeStop()
    external fun nativeSendTouch(action: Byte, pointerId: Byte, x: Float, y: Float)
    external fun nativeSendKey(action: Byte, keyCode: Int, metaState: Int, scanCode: Int)
}
