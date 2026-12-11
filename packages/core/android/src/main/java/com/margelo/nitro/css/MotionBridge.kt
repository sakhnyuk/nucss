package com.margelo.nitro.css

import android.animation.ValueAnimator
import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Log
import android.view.View
import com.margelo.nitro.renderer.AndroidHost
import com.nucss.motion.MotionClock
import com.nucss.motion.MotionStats
import com.nucss.paint.CssPaint
import java.nio.ByteBuffer

/**
 * The animator's side of the engine on Android (`ios/MotionBridge.swift`): the hooks registered with
 * `nuc_set_node_animator` (android/jni/NucJni.cpp) arrive here through [NucNative], and the
 * system's "Remove animations" setting becomes the `prefers-reduced-motion` media feature.
 */
internal object MotionBridge {
  private var started = false

  /** Called once, when the engine's hooks are registered. */
  fun start() {
    if (started) return
    started = true
    NitroCssPaintHost.install()
    watchReducedMotion()
    if (MotionStats.on) {
      // The three clocks are one (android/jni/NucJni.cpp `now`): said once, with the numbers.
      val native = NucNative.motionNow()
      val java = System.nanoTime() * 1e-9
      Log.d(MotionStats.TAG, "clock: the engine's now() %.6f s, System.nanoTime() %.6f s, apart %.3f ms".format(native, java, (java - native) * 1000))
      // Why no platform animator is used (docs/internals/MOTION.md, "Android"): its updates run on this thread too.
      ValueAnimator.ofFloat(0f, 1f).apply {
        duration = 50
        var said = false
        addUpdateListener {
          if (!said) {
            said = true
            Log.d(MotionStats.TAG, "a ValueAnimator's update runs on thread '${Thread.currentThread().name}', the main looper: ${Looper.myLooper() == Looper.getMainLooper()}")
          }
        }
        start()
      }
    }
  }

  /** A view's motion records, immediately before the paint batch they belong to. */
  fun motion(view: View, records: ByteBuffer) = CssPaint.motion(records, view)

  /**
   * `prefers-reduced-motion: reduce` is the animator duration scale at 0: what Settings ›
   * Accessibility › Color and motion › "Remove animations" sets (with the two window scales), and
   * what the developer option "Animator duration scale: off" sets. Nothing is switched off here:
   * the stylesheet decides what the feature means, as on the web, and no other value of the scale
   * stretches CSS time.
   *
   * The system tells an app that is not in front about a changed setting late (about ten seconds,
   * seen on Android 16), so the setting is also read whenever the app is shown again
   * ([appShown], from the clock's lifecycle watch).
   */
  private fun watchReducedMotion() {
    readReducedMotion()
    val resolver = resolver() ?: return
    resolver.registerContentObserver(
      Settings.Global.getUriFor(Settings.Global.ANIMATOR_DURATION_SCALE),
      false,
      object : ContentObserver(Handler(Looper.getMainLooper())) {
        override fun onChange(selfChange: Boolean) = readReducedMotion()
      },
    )
    MotionClock.watchLifecycle()
  }

  /** An activity of the app was started: what changed while it was away is read now. */
  fun appShown() = readReducedMotion()

  private var reduced: Boolean? = null

  private fun readReducedMotion() {
    // The setting itself: ValueAnimator's own copy of it follows a little later.
    val scale = resolver()?.let { Settings.Global.getFloat(it, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) }
    val reduce = if (scale != null) scale == 0f else !ValueAnimator.areAnimatorsEnabled()
    if (reduce == reduced) return
    reduced = reduce
    NucNative.setReducedMotion(reduce)
  }

  private fun resolver() =
    try {
      AndroidHost.activity.applicationContext.contentResolver
    } catch (_: IllegalStateException) {
      null
    }
}
