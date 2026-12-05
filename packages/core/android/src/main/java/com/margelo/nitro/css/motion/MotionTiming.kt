// A keyframe animation at a moment: where it is in its time, and where a progress is among key
// frames (CSS Animations 1 §3 with the timing model of Web Animations 1 §4.5–4.8). A port of
// crates/css-motion/src/sample.rs, which the engine uses for the layout properties and text
// metrics it steps itself; checked against its numbers (crates/css-motion/tests/vectors/timing.txt).
// Platform-independent.

package com.margelo.nitro.css.motion

import kotlin.math.floor

internal object MotionTiming {
  const val BEFORE = 0
  const val ACTIVE = 1
  const val AFTER = 2

  /** Where an animation is at a moment. */
  data class At(
    /** [BEFORE] its delay has passed, [ACTIVE], or [AFTER] its last iteration. */
    val phase: Int,
    /** The iteration it is in, from 0. */
    val iteration: Double,
    /**
     * How far through one run of the key frames it is, 0 … 1, after the direction. `null`: the
     * animation has no effect now (before its delay without a backwards fill, after its end
     * without a forwards fill).
     */
    val progress: Double?,
  )

  /** Seconds of its iterations; infinite for `infinite`. 0 when the duration or the count is 0. */
  fun activeDuration(durationMs: Float, iterations: Float): Double {
    val duration = maxOf(durationMs.toDouble() / 1000.0, 0.0)
    val count = if (iterations < 0f) Double.POSITIVE_INFINITY else iterations.toDouble()
    return if (duration == 0.0 || count == 0.0) 0.0 else duration * count
  }

  /**
   * Where an animation is `elapsed` seconds after it started (its delay included; a paused one
   * is frozen by its caller).
   */
  fun at(durationMs: Float, delayMs: Float, iterationCount: Float, direction: Int, fill: Int, elapsed: Double): At {
    val delay = delayMs.toDouble() / 1000.0
    val duration = maxOf(durationMs.toDouble() / 1000.0, 0.0)
    val iterations = if (iterationCount < 0f) Double.POSITIVE_INFINITY else iterationCount.toDouble()
    val active = if (duration == 0.0 || iterations == 0.0) 0.0 else duration * iterations
    val phase =
      when {
        elapsed < delay -> BEFORE
        elapsed >= delay + active -> AFTER
        else -> ACTIVE
      }
    // `none` 0, `forwards` 1, `backwards` 2, `both` 3.
    val fillsBack = fill == 3 || fill == 2
    val fillsForward = fill == 3 || fill == 1
    // The active time: how long it has been in its iterations, held at an end by a fill.
    val time: Double =
      when (phase) {
        BEFORE -> if (fillsBack) 0.0 else return At(phase, 0.0, null)
        ACTIVE -> elapsed - delay
        else -> if (fillsForward) active else return At(phase, 0.0, null)
      }
    // The overall progress, in iterations.
    val overall = if (duration == 0.0) (if (phase == BEFORE) 0.0 else iterations) else time / duration
    val finite = !overall.isInfinite() && !overall.isNaN()
    val whole = finite && overall == floor(overall)
    val iteration: Double
    val simple: Double
    when {
      // An infinite count of iterations of no length: Web Animations takes the first.
      !finite -> { iteration = 0.0; simple = 1.0 }
      // At the end of the last iteration it is at that iteration's end, not at the start of one more.
      whole && overall > 0.0 && phase == AFTER -> { iteration = overall - 1.0; simple = 1.0 }
      else -> { iteration = floor(overall); simple = overall - floor(overall) }
    }
    val odd = iteration % 2.0 == 1.0
    val backward =
      when (direction) {
        1 -> true
        2 -> odd
        3 -> !odd
        else -> false
      }
    return At(phase, iteration, if (backward) 1.0 - simple else simple)
  }

  fun at(a: AnimationSpec, elapsed: Double): At = at(a.duration, a.delay, a.iterations, a.direction, a.fill, elapsed)

  /** Where a progress is among key frames. */
  data class Segment(val from: Int, val to: Int, val share: Double)

  /**
   * Where `progress` (0 … 1) is among `frames` (by ascending offset, each with the easing of the
   * segment that starts there): the frame it comes from, the frame it goes to, and the eased
   * share of the way. At or after the last frame both are the last and the share is 1; of several
   * frames at one offset the last counts. `null` without frames.
   */
  fun segment(frames: List<KeyframeSpec>, progress: Double): Segment? {
    val last = frames.size - 1
    if (last < 0) return null
    var from = 0
    for (i in last downTo 0) {
      if (frames[i].offset.toDouble() <= progress) {
        from = i
        break
      }
    }
    if (from == last) return Segment(last, last, 1.0)
    val a = frames[from].offset.toDouble()
    val b = frames[from + 1].offset.toDouble()
    val span = b - a
    val t = if (span > 0.0) ((progress - a) / span).coerceIn(0.0, 1.0) else 1.0
    return Segment(from, from + 1, MotionCurves.ease(frames[from].curve, t))
  }
}
