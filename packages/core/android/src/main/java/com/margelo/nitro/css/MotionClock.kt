package com.margelo.nitro.css

import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.Choreographer
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import com.margelo.nitro.css.motion.MotionSchedule
import com.margelo.nitro.renderer.AndroidHost

/**
 * What gives the animator time on Android: one `Choreographer` frame callback and a `Handler`, on
 * the main thread, behind the decisions of [MotionSchedule]. The Android form of
 * `ios/MotionBridge.swift`'s `MotionClock` — with one difference that matters: on iOS only the
 * engine's own motion (layout per frame) needs frames, because Core Animation plays the rest in the
 * render server; here every running transition and animation is sampled in this frame callback,
 * on the UI thread, which is also NitroUI's JS thread (docs/internals/MOTION.md, "Android").
 *
 * The clock is `CLOCK_MONOTONIC` in seconds: `System.nanoTime()`, the Choreographer's frame times
 * and the engine's `now()` (android/jni/NucJni.cpp) share it. The frame's time, not the time the
 * callback happens to run at, is what the engine's tick and the views' sampling get.
 *
 * The frame callback runs in the Choreographer's animation phase, before the frame's traversal, so
 * what it writes to the views is drawn in the same frame.
 */
internal object MotionClock : Choreographer.FrameCallback {
  private val handler = Handler(Looper.getMainLooper())

  private val platform: MotionSchedule.Platform =
    object : MotionSchedule.Platform {
      override fun now(): Double = System.nanoTime() * 1e-9

      override fun postFrame() = Choreographer.getInstance().postFrameCallback(this@MotionClock)

      override fun cancelFrame() = Choreographer.getInstance().removeFrameCallback(this@MotionClock)

      override fun postTimer(kind: Int, delay: Double) {
        val r = if (kind == MotionSchedule.ENGINE_TIMER) engineTimer else clientTimer
        handler.removeCallbacks(r)
        handler.postDelayed(r, Math.ceil(delay * 1000.0).toLong())
      }

      override fun cancelTimer(kind: Int) {
        handler.removeCallbacks(if (kind == MotionSchedule.ENGINE_TIMER) engineTimer else clientTimer)
      }
    }

  private val schedule: MotionSchedule =
    MotionSchedule(platform) { now -> NucNative.motionTick(now) }.also {
      if (MotionStats.on) it.measure = MotionStats::parts
    }
  private val engineTimer: Runnable = Runnable { schedule.timer(MotionSchedule.ENGINE_TIMER) }
  private val clientTimer: Runnable = Runnable { schedule.timer(MotionSchedule.CLIENT_TIMER) }
  private var lifecycle = false

  /** The time records and paint that arrive now belong to. */
  fun now(): Double = schedule.now()

  fun engineSchedule(mode: Int, delay: Double) {
    watchLifecycle()
    schedule.engineSchedule(mode, delay)
    if (mode != 1) MotionStats.runEnded()
  }

  /** A view's motion was just sampled by its owner: `wake` says when it wants the next sample. */
  fun wake(client: MotionSchedule.Client, wake: Double) {
    watchLifecycle()
    schedule.wake(client, wake)
  }

  override fun doFrame(frameTimeNanos: Long) {
    val time = frameTimeNanos * 1e-9
    if (MotionStats.on) {
      val start = System.nanoTime()
      schedule.frame(time)
      MotionStats.frame(frameTimeNanos, start, System.nanoTime() - start)
      if (schedule.isIdle) MotionStats.runEnded()
    } else {
      schedule.frame(time)
    }
  }

  /**
   * Nothing runs while no activity of the app is started: an infinite animation must not keep a
   * backgrounded app awake. Motion goes on by time when it is shown again.
   */
  fun watchLifecycle() {
    if (lifecycle) return
    val host =
      try {
        AndroidHost.activity
      } catch (_: IllegalStateException) {
        return
      }
    lifecycle = true
    // Until the activity says it is started nothing runs. An observer added late is told at once
    // what it missed, so it doesn't matter where in the activity's start the package began.
    schedule.pause()
    host.lifecycle.addObserver(
      LifecycleEventObserver { _, event ->
        when (event) {
          Lifecycle.Event.ON_START -> {
            MotionBridge.appShown()
            schedule.resume()
          }
          Lifecycle.Event.ON_STOP -> {
            schedule.pause()
            MotionStats.runEnded()
          }
          // The activity is gone (a new one may follow it): whoever asks for time next watches that one.
          Lifecycle.Event.ON_DESTROY -> lifecycle = false
          else -> {}
        }
      },
    )
  }
}

/**
 * Measuring (docs/internals/MOTION.md, "Android"): with `adb shell setprop log.tag.NitroCssMotion DEBUG`
 * set before the app starts, every run of frames reports to the log how long the frame callback
 * took (the engine's tick with its layout and frame delivery, and the sampling of the views), how
 * regular the frames were and how many painted views a frame gave a new size.
 */
internal object MotionStats {
  const val TAG = "NitroCssMotion"
  val on: Boolean = Log.isLoggable(TAG, Log.DEBUG)

  /** Painted views that got a new size, since the app started. */
  var resized = 0
  private var resizedAtFrame = 0
  private val work = ArrayList<Long>()
  private val stamps = ArrayList<Long>()
  private val resizes = ArrayList<Int>()
  /** How long after its frame's time each callback started. */
  private val late = ArrayList<Long>()
  /** The engine's ticks (the frames that had one), the views' sampling, and how many views a frame sampled. */
  private val ticks = ArrayList<Double>()
  private val samplings = ArrayList<Double>()
  private val sampledViews = ArrayList<Int>()

  fun parts(tick: Double, sampling: Double, sampled: Int) {
    if (tick >= 0) ticks.add(tick * 1000)
    samplings.add(sampling * 1000)
    sampledViews.add(sampled)
  }

  fun frame(frameTimeNanos: Long, startNanos: Long, workNanos: Long) {
    work.add(workNanos)
    stamps.add(frameTimeNanos)
    late.add(startNanos - frameTimeNanos)
    resizes.add(resized - resizedAtFrame)
    resizedAtFrame = resized
    // Motion that never ends (an infinite animation) reports every few seconds.
    if (work.size >= WINDOW) runEnded()
  }

  /** Frames per report while a run goes on. */
  private const val WINDOW = 240

  /** A run of frames ended: its numbers go to the log. */
  fun runEnded() {
    if (!on || work.size < 2) {
      clear()
      return
    }
    val ms = work.map { it / 1e6 }.sorted()
    val gaps = stamps.zipWithNext { a, b -> (b - a) / 1e6 }.sorted()
    val lateness = late.map { it / 1e6 }.sorted()
    fun at(v: List<Double>, q: Double) = v[minOf((v.size * q).toInt(), v.size - 1)]
    val slowest = work.indices.maxByOrNull { work[it] } ?: 0
    Log.d(
      TAG,
      ("motion stats: %d frames; callback ms p50 %.3f p95 %.3f max %.3f; frame gap ms p50 %.2f p95 %.2f max %.2f; " +
        "frames over 1.5 gaps: %d; callback starts ms after its frame's time p50 %.2f max %.2f; " +
        "views resized: %d in the slowest frame, at most %d, median %d; " +
        "engine ticks: %d, ms p50 %.3f p95 %.3f max %.3f; sampling ms p50 %.3f p95 %.3f max %.3f; views sampled median %d max %d")
        .format(
          ms.size, at(ms, 0.5), at(ms, 0.95), ms.last(), at(gaps, 0.5), at(gaps, 0.95), gaps.last(),
          gaps.count { it > 1.5 * at(gaps, 0.5) }, at(lateness, 0.5), lateness.last(),
          resizes[slowest], resizes.max(), resizes.sorted()[resizes.size / 2],
          ticks.size, q(ticks, 0.5), q(ticks, 0.95), ticks.maxOrNull() ?: 0.0,
          q(samplings, 0.5), q(samplings, 0.95), samplings.maxOrNull() ?: 0.0,
          sampledViews.sorted().getOrElse(sampledViews.size / 2) { 0 }, sampledViews.maxOrNull() ?: 0,
        ),
    )
    clear()
  }

  private fun q(values: List<Double>, quantile: Double): Double {
    if (values.isEmpty()) return 0.0
    val sorted = values.sorted()
    return sorted[minOf((sorted.size * quantile).toInt(), sorted.size - 1)]
  }

  private fun clear() {
    ticks.clear()
    samplings.clear()
    sampledViews.clear()
    work.clear()
    stamps.clear()
    resizes.clear()
    late.clear()
    resizedAtFrame = resized
  }
}
