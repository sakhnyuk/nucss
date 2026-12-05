// The curves of motion in closed form: CSS's easing functions and a spring by its stiffness and
// damping. A port of crates/css-motion/src/easing.rs and of `sample::curve`: the engine times
// events, reversing and the layout properties it steps itself with those, so what this host shows
// of a visual property is in step with them. Checked against the engine's numbers
// (crates/css-motion/tests/vectors/easing.txt). Platform-independent.

package com.margelo.nitro.css.motion

import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.sin
import kotlin.math.sqrt

internal object MotionCurves {
  /** A cubic Bézier easing with control points `(x1, y1)`, `(x2, y2)` at progress `t`. */
  fun cubic(x1: Double, y1: Double, x2: Double, y2: Double, t0: Double): Double {
    val t = t0.coerceIn(0.0, 1.0)
    fun bez(a: Double, b: Double, u: Double): Double {
      val m = 1.0 - u
      return 3.0 * a * u * (m * m) + 3.0 * b * u * u * m + u * u * u
    }
    // The `u` whose x is `t`, by bisection (x is monotone for x1, x2 in 0 … 1).
    var lo = 0.0
    var hi = 1.0
    repeat(40) {
      val mid = (lo + hi) / 2.0
      if (bez(x1, x2, mid) < t) lo = mid else hi = mid
    }
    return bez(y1, y2, (lo + hi) / 2.0)
  }

  /** `steps(n, position)` at progress `t` (CSS Easing 1 §3); an unknown position is `jump-end`. */
  fun steps(count: Int, position: Int, t0: Double): Double {
    val n = maxOf(count, 1).toDouble()
    val t = t0.coerceIn(0.0, 1.0)
    val jumps: Double
    val offset: Double
    when (position) {
      0 -> { jumps = n; offset = 1.0 }
      2 -> { jumps = n - 1.0; offset = 0.0 }
      3 -> { jumps = n + 1.0; offset = 1.0 }
      else -> { jumps = n; offset = 0.0 }
    }
    val step = if (t >= 1.0) jumps else floor(t * n) + offset
    return (step / maxOf(jumps, 1.0)).coerceIn(0.0, 1.0)
  }

  /** `linear(…)` at progress `t`: the line between the points around it (CSS Easing 2). */
  fun linear(points: List<LinearPoint>, t0: Double): Double {
    if (points.isEmpty()) return t0
    // In single precision, as the engine computes it.
    val t = t0.toFloat()
    val first = points[0]
    if (t <= first.input) return first.output.toDouble()
    for (i in 0 until points.size - 1) {
      val a = points[i]
      val b = points[i + 1]
      if (t <= b.input) {
        if (b.input == a.input) return b.output.toDouble()
        val u = (t - a.input) / (b.input - a.input)
        return (a.output + (b.output - a.output) * u).toDouble()
      }
    }
    return points[points.size - 1].output.toDouble()
  }

  /** The output of an easing at `t` (0 … 1) of its segment. A spring is no easing of a segment: linear. */
  fun ease(curve: MotionCurve, t: Double): Double =
    when (curve) {
      is MotionCurve.Cubic ->
        when {
          // `linear`, exactly (the solver gives it within its tolerance).
          curve.x1 == curve.y1 && curve.x2 == curve.y2 -> t
          t <= 0.0 -> 0.0
          t >= 1.0 -> 1.0
          else -> cubic(curve.x1.toDouble(), curve.y1.toDouble(), curve.x2.toDouble(), curve.y2.toDouble(), t)
        }
      is MotionCurve.Steps -> steps(curve.count, curve.position, t)
      is MotionCurve.Points -> linear(curve.points, t)
      is MotionCurve.Spring -> t
    }

  /**
   * How far a spring of mass 1 is from its target `t` s after its start, as a share of the distance
   * (1 at the start), started with `v0` distances per second toward the target.
   */
  fun springDisplacement(stiffness: Double, damping: Double, v0: Double, t0: Double): Double {
    val t = maxOf(t0, 0.0)
    val w = sqrt(maxOf(stiffness, 1e-9))
    val z = damping / (2.0 * w)
    val x0 = 1.0
    val dx0 = -v0
    return when {
      abs(z - 1.0) < 1e-6 -> exp(-w * t) * (x0 + (dx0 + w * x0) * t)
      z < 1.0 -> {
        val wd = w * sqrt(1.0 - z * z)
        exp(-z * w * t) * (x0 * cos(wd * t) + (dx0 + z * w * x0) / wd * sin(wd * t))
      }
      else -> {
        val s = sqrt(z * z - 1.0)
        val r1 = -w * (z - s)
        val r2 = -w * (z + s)
        val b = (dx0 - r1 * x0) / (r2 - r1)
        val a = x0 - b
        a * exp(r1 * t) + b * exp(r2 * t)
      }
    }
  }
}

/**
 * The time course of a transition: how long it runs after its delay, and its progress (0 → 1,
 * beyond for a curve that overshoots) at each moment of it.
 */
internal class TransitionTiming(private val curve: MotionCurve, durationMs: Float) {
  /** After the delay, s: the duration, or a spring's settle time. */
  val seconds: Double =
    if (curve is MotionCurve.Spring) maxOf(curve.settle, 0f).toDouble() / 1000.0 else maxOf(durationMs, 0f).toDouble() / 1000.0

  /** The progress `elapsed` s after the delay; `v0`: a spring's start velocity, distances per second. */
  fun progress(elapsed: Double, v0: Double = 0.0): Double {
    if (seconds <= 0.0 || elapsed >= seconds) return 1.0
    if (elapsed <= 0.0) return 0.0
    return when (curve) {
      is MotionCurve.Spring ->
        1.0 - MotionCurves.springDisplacement(curve.stiffness.toDouble(), curve.damping.toDouble(), v0, elapsed)
      else -> MotionCurves.ease(curve, elapsed / seconds)
    }
  }
}
