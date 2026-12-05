// The motion of one view: the transitions and keyframe animations the engine announced for it
// (motion records), and what each animated style shows at a moment.
//
//   shown(style) = the last keyframe animation in the list that has an effect on it now
//               ?? the running transition's value
//               ?? the model value (what the last paint batch set)
//
// The engine decides what animates, for how long and along which curve, and times the events; a
// host that owns every frame only has to say what is on screen at the frame's time. So there is
// no animation object per property here: records in, a time in, values out. The view's painter
// draws the values (`Host`), exactly as it draws a paint batch's.
//
// - A transition starts from `from` of its record, else from what the view shows when the record
//   arrives — a running transition's value, a keyframe animation's — which this host knows
//   exactly, because it computed it. It ends at the model value, read at every sample: a paint
//   record under a running transition moves its end.
// - During a transition's delay the view shows the start (the paint batch has set the model to
//   the end already). When it ends its override goes and the model shows.
// - An animation's place in its time comes from the record's `elapsed` and the clock; direction,
//   iterations, fill and pause are the timing model's (MotionTiming). A key frame without a value
//   takes what is under the animation at that moment (CSS's implicit key frames).
// - Values that have nothing between them switch at the eased middle.
//
// The Android counterpart of ios/Motion's TransitionRunner, KeyframeRunner, KeyframeTransforms,
// KeyframeBox and EffectMotion together: those exist to describe an animation to Core Animation
// ahead of time. Platform-independent.

package com.margelo.nitro.css.motion

import com.margelo.nitro.css.paint.StyleValue

internal class ViewMotion(private val host: Host) {
  interface Host : StyleMix.Colors {
    /**
     * The style's model value as it takes part in mixing: what the last paint batch set, and where
     * that is "not set", what the view shows then (its own alpha, no transform, no shadow, …).
     */
    fun base(style: Int): StyleValue

    /** A value of the style as it takes part in mixing: "not set" as in [base]. */
    fun resolved(style: Int, value: StyleValue): StyleValue
  }

  private class Transition(
    val spec: TransitionSpec,
    val from: StyleValue,
    /** Clock seconds its active time starts at (after its delay). */
    val start: Double,
  ) {
    val timing = TransitionTiming(spec.curve, spec.duration)
  }

  private class Animation(
    val spec: AnimationSpec,
    /** Clock seconds its time (delay included) started at. */
    val begin: Double,
  ) {
    /** Seconds into its time: frozen while paused. */
    fun elapsed(now: Double): Double = if (spec.paused) spec.elapsed.toDouble() / 1000.0 else now - begin
  }

  private val transitions = LinkedHashMap<Int, Transition>()
  private var animations: List<Animation> = emptyList()

  /** Nothing of the view is in motion and nothing holds a value. */
  val isEmpty: Boolean get() = transitions.isEmpty() && animations.isEmpty()

  /** The styles a transition of this view is running or waiting on. */
  val transitioning: Set<Int> get() = transitions.keys

  /**
   * Takes the view's records, at clock time `now`, immediately before the paint batch they belong
   * to. The start of an announced transition is what the view shows now, before anything of this
   * batch takes effect.
   */
  fun records(list: List<MotionRecord>, now: Double) {
    var newAnimations: List<AnimationSpec>? = null
    // What is on screen now, with the animations that ran until this batch.
    var screen: Map<Int, StyleValue>? = null
    for (r in list) {
      when (r) {
        is MotionRecord.Transition -> {
          val spec = r.spec
          val from =
            spec.from?.let { host.resolved(spec.style, it) }
              ?: (screen ?: HashMap<Int, StyleValue>().also { sample(now, it); screen = it })[spec.style]
              ?: host.base(spec.style)
          transitions[spec.style] = Transition(spec, from, now + spec.delay.toDouble() / 1000.0)
        }
        is MotionRecord.Cancel -> {
          // Its value on screen is no start of anything after it.
          if (transitions.remove(r.style) != null) screen = null
        }
        is MotionRecord.Animations -> newAnimations = r.list
      }
    }
    newAnimations?.let { list ->
      // Where each one is comes with every list: the engine's clock is the one that counts.
      animations = list.map { Animation(it, now - it.elapsed.toDouble() / 1000.0) }
    }
  }

  /**
   * What the view shows at clock time `now`: fills `out` with the value of every style in motion
   * (a style not in it shows its model value) and answers when it changes next ([Wake]).
   */
  fun sample(now: Double, out: MutableMap<Int, StyleValue>): Double {
    out.clear()
    var wake = Wake.NEVER
    val it = transitions.entries.iterator()
    while (it.hasNext()) {
      val (style, t) = it.next()
      val elapsed = now - t.start
      if (elapsed >= t.timing.seconds) {
        // Over: the model value shows.
        it.remove()
        continue
      }
      if (elapsed < 0) {
        out[style] = t.from
        wake = minOf(wake, t.start)
        continue
      }
      out[style] = value(t, host.base(style), elapsed)
      wake = Wake.FRAMES
    }
    for (a in animations) {
      val elapsed = a.elapsed(now)
      val at = MotionTiming.at(a.spec, elapsed)
      if (!a.spec.paused) {
        when (at.phase) {
          MotionTiming.BEFORE -> wake = minOf(wake, a.begin + a.spec.delay.toDouble() / 1000.0)
          MotionTiming.ACTIVE -> wake = Wake.FRAMES
          else -> {}
        }
      }
      val progress = at.progress ?: continue
      for (track in a.spec.tracks) {
        val segment = MotionTiming.segment(track.frames, progress) ?: continue
        // What is under this animation: an earlier animation's value, a transition's, the model's.
        val under = out[track.style] ?: host.base(track.style)
        val from = track.frames[segment.from].value?.let { host.resolved(track.style, it) } ?: under
        val to = track.frames[segment.to].value?.let { host.resolved(track.style, it) } ?: under
        out[track.style] =
          if (segment.from == segment.to) to
          else StyleMix.mix(track.style, from, to, segment.share, host) ?: if (segment.share < 0.5) from else to
      }
    }
    return wake
  }

  private fun value(t: Transition, to: StyleValue, elapsed: Double): StyleValue {
    val style = t.spec.style
    // A spring that took over a moving value keeps each component's speed.
    if (t.spec.curve is MotionCurve.Spring && t.spec.velocity.isNotEmpty()) {
      val a = StyleMix.components(style, t.from)
      val b = StyleMix.components(style, to)
      if (a != null && b != null && a.size == b.size) {
        val c =
          DoubleArray(a.size) { i ->
            val distance = b[i] - a[i]
            if (distance == 0.0) return@DoubleArray b[i]
            // The record's speeds are in the style's units per second; the spring's in distances.
            val v0 = t.spec.velocity.getOrElse(i) { 0f }.toDouble() / distance
            a[i] + distance * t.timing.progress(elapsed, v0)
          }
        StyleMix.fromComponents(style, c)?.let { return it }
      }
    }
    val p = t.timing.progress(elapsed)
    return StyleMix.mix(style, t.from, to, p, host) ?: if (p < 0.5) t.from else to
  }
}
