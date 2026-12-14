package com.nucss.rn

import android.view.Window
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.interfaces.ExtraWindowEventListener

/**
 * Safely binds ReactContext ExtraWindowEventListener (Modal / Dialog windows) with LinkageError
 * fallback if the interface is absent at runtime.
 */
internal class NucExtraWindowHelper(
  private val reactContext: ReactApplicationContext,
  private val onCreateWindow: (Window) -> Unit,
  private val onDestroyWindow: (Window) -> Unit,
) {
  private var listener: Any? = null

  fun start() {
    if (listener != null) return
    try {
      val extraListener = object : ExtraWindowEventListener {
        override fun onExtraWindowCreate(window: Window) {
          onCreateWindow(window)
        }

        override fun onExtraWindowDestroy(window: Window) {
          onDestroyWindow(window)
        }
      }
      reactContext.addExtraWindowEventListener(extraListener)
      listener = extraListener
    } catch (_: LinkageError) {
      // Older RN version without ExtraWindowEventListener.
    } catch (_: Throwable) {
      // Defensive fallback.
    }
  }

  fun stop() {
    val active = listener ?: return
    listener = null
    try {
      reactContext.removeExtraWindowEventListener(active as ExtraWindowEventListener)
    } catch (_: LinkageError) {
      // Ignore.
    } catch (_: Throwable) {
      // Ignore.
    }
  }
}
