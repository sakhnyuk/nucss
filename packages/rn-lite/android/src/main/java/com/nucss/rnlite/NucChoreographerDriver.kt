package com.nucss.rnlite

import android.os.Handler
import android.os.Looper
import android.view.Choreographer
import com.facebook.react.bridge.LifecycleEventListener
import com.facebook.react.bridge.ReactApplicationContext
import com.facebook.react.bridge.UiThreadUtil
import com.facebook.react.common.LifecycleState
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.ceil

/**
 * On-demand Android Choreographer + Handler one-shot timer driver for @nucss/rn-lite motion.
 * Consumes 0% CPU when idle (mode == 0) and pauses automatically when the host Activity pauses.
 */
internal class NucChoreographerDriver(
  private val reactContext: ReactApplicationContext,
  private val onTick: () -> Unit,
) : Choreographer.FrameCallback, LifecycleEventListener {

  private val mainHandler = Handler(Looper.getMainLooper())
  private val disposed = AtomicBoolean(false)

  private var started = false
  private var paused = (reactContext.lifecycleState != LifecycleState.RESUMED)
  private var desiredMode = MODE_OFF
  private var desiredDelayMs = 0.0
  private var lastAppliedSeq = 0L
  private var framePosted = false

  private val onceRunnable = Runnable {
    if (disposed.get() || paused || !started) {
      return@Runnable
    }
    desiredMode = MODE_OFF
    onTick()
  }

  fun start() {
    if (disposed.get()) return
    runOnUi {
      if (disposed.get() || started) return@runOnUi
      started = true
      paused = (reactContext.lifecycleState != LifecycleState.RESUMED)
      reactContext.addLifecycleEventListener(this)
    }
  }

  fun dispose() {
    disposed.set(true)
    runOnUi {
      started = false
      paused = true
      desiredMode = MODE_OFF
      cancelAllOnUi()
      try {
        reactContext.removeLifecycleEventListener(this)
      } catch (_: Throwable) {
        // Ignore if context already torn down.
      }
    }
  }

  fun schedule(mode: Int, delayMs: Double, seq: Long) {
    if (disposed.get()) return
    runOnUi {
      if (disposed.get()) return@runOnUi
      if (seq < lastAppliedSeq) return@runOnUi
      lastAppliedSeq = seq
      if (!started) {
        started = true
        paused = (reactContext.lifecycleState != LifecycleState.RESUMED)
        reactContext.addLifecycleEventListener(this)
      }
      desiredMode = mode
      desiredDelayMs = delayMs
      applyDesiredOnUi()
    }
  }

  override fun doFrame(frameTimeNanos: Long) {
    framePosted = false
    if (disposed.get() || paused || !started || desiredMode != MODE_EVERY_FRAME) {
      return
    }
    onTick()
    if (!disposed.get() && !paused && started && desiredMode == MODE_EVERY_FRAME && !framePosted) {
      framePosted = true
      Choreographer.getInstance().postFrameCallback(this)
    }
  }

  override fun onHostResume() {
    runOnUi {
      if (disposed.get() || !started) return@runOnUi
      paused = false
      if (desiredMode != MODE_OFF) {
        onTick()
        applyDesiredOnUi()
      }
    }
  }

  override fun onHostPause() {
    runOnUi {
      paused = true
      cancelAllOnUi()
    }
  }

  override fun onHostDestroy() {
    // Pause without unregistering LifecycleEventListener or permanently tearing down,
    // so Activity recreation/resume restores active animations cleanly.
    // Permanent cleanup happens strictly in dispose() during runtime uninstall.
    onHostPause()
  }

  private fun cancelAllOnUi() {
    if (framePosted) {
      framePosted = false
      try {
        Choreographer.getInstance().removeFrameCallback(this)
      } catch (_: Throwable) {
        // Ignore.
      }
    }
    mainHandler.removeCallbacks(onceRunnable)
  }

  private fun applyDesiredOnUi() {
    if (disposed.get() || paused || !started) {
      cancelAllOnUi()
      return
    }
    when (desiredMode) {
      MODE_OFF -> cancelAllOnUi()
      MODE_EVERY_FRAME -> {
        mainHandler.removeCallbacks(onceRunnable)
        if (!framePosted) {
          framePosted = true
          Choreographer.getInstance().postFrameCallback(this)
        }
      }
      MODE_ONCE -> {
        if (framePosted) {
          framePosted = false
          Choreographer.getInstance().removeFrameCallback(this)
        }
        mainHandler.removeCallbacks(onceRunnable)
        val ms =
          if (desiredDelayMs.isFinite() && desiredDelayMs > 0.0) {
            ceil(desiredDelayMs).toLong().coerceAtLeast(0L)
          } else {
            0L
          }
        if (ms <= 0L) {
          mainHandler.post(onceRunnable)
        } else {
          mainHandler.postDelayed(onceRunnable, ms)
        }
      }
    }
  }

  private fun runOnUi(block: () -> Unit) {
    if (UiThreadUtil.isOnUiThread()) {
      block()
    } else {
      mainHandler.post(block)
    }
  }

  companion object {
    const val MODE_OFF = 0
    const val MODE_EVERY_FRAME = 1
    const val MODE_ONCE = 2
  }
}
