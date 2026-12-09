// A view's motion (ViewMotion.kt): records and a time in, what each style shows out. The clock is
// the test's.

package com.margelo.nitro.css.motion

import com.margelo.nitro.css.paint.SID
import com.margelo.nitro.css.paint.StyleValue
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** A view whose model values are a map; "not set" is 1 for an opacity, no transform, no color. */
private class FakeHost : ViewMotion.Host {
  val model = HashMap<Int, StyleValue>()

  override fun base(style: Int): StyleValue = resolved(style, model[style] ?: StyleValue.Null)

  override fun resolved(style: Int, value: StyleValue): StyleValue =
    when {
      value != StyleValue.Null -> value
      style == SID.OPACITY -> num(1f)
      StyleMix.isTransform(style) -> tf()
      StyleMix.isColor(style) -> StyleValue.Rgba(0, 0, 0, 0)
      else -> value
    }

  override fun argb(value: StyleValue): Int? = plainColors.argb(value)
}

private val LINEAR = MotionCurve.Cubic(0f, 0f, 1f, 1f)

private fun transition(
  style: Int,
  duration: Float = 200f,
  delay: Float = 0f,
  curve: MotionCurve = LINEAR,
  from: StyleValue? = null,
  velocity: List<Float> = emptyList(),
) = MotionRecord.Transition(TransitionSpec(style, duration, delay, curve, from, velocity))

private fun frame(offset: Float, value: StyleValue?, curve: MotionCurve = LINEAR) = KeyframeSpec(offset, curve, value)

private fun animation(
  id: Long,
  tracks: List<TrackSpec>,
  duration: Float = 1000f,
  delay: Float = 0f,
  iterations: Float = 1f,
  direction: Int = 0,
  fill: Int = 0,
  paused: Boolean = false,
  elapsed: Float = 0f,
) = AnimationSpec(id, "a$id", duration, delay, iterations, direction, fill, paused, elapsed, LINEAR, tracks)

private fun fade(from: Float? = 1f, to: Float? = 0f) = TrackSpec(SID.OPACITY, listOf(frame(0f, from?.let(::num)), frame(1f, to?.let(::num))))

class ViewMotionTests {
  private val host = FakeHost()
  private val motion = ViewMotion(host)
  private val shown = HashMap<Int, StyleValue>()

  private fun sample(at: Double): Double = motion.sample(at, shown)

  private fun opacity(): Float? = (shown[SID.OPACITY] as? StyleValue.Number)?.value

  /** A paint batch: the model changes. */
  private fun paint(style: Int, value: StyleValue) {
    host.model[style] = value
  }

  @Test
  fun aTransitionGoesFromWhatWasShownToTheModelThenLeaves() {
    paint(SID.OPACITY, num(1f))
    motion.records(listOf(transition(SID.OPACITY)), 10.0)
    paint(SID.OPACITY, num(0.2f))
    // At once: the start, not the end the paint batch just set.
    assertEquals(Wake.FRAMES, sample(10.0))
    assertEquals(1f, opacity())
    sample(10.1)
    assertEquals(0.6f, opacity()!!, 1e-6f)
    assertEquals(Wake.FRAMES, sample(10.199))
    // Over: nothing is overridden, the model shows, and nothing asks for time.
    assertEquals(Wake.NEVER, sample(10.201))
    assertNull(opacity())
    assertTrue(motion.isEmpty)
  }

  @Test
  fun duringItsDelayATransitionShowsItsStartAndWaits() {
    paint(SID.OPACITY, num(1f))
    motion.records(listOf(transition(SID.OPACITY, delay = 300f)), 10.0)
    paint(SID.OPACITY, num(0f))
    assertEquals(10.3, sample(10.0), 1e-9)
    assertEquals(1f, opacity())
    assertEquals(10.3, sample(10.25), 1e-9)
    assertEquals(1f, opacity())
    assertEquals(Wake.FRAMES, sample(10.4))
    assertEquals(0.5f, opacity()!!, 1e-6f)
  }

  @Test
  fun aNegativeDelayStartsPartWay() {
    paint(SID.OPACITY, num(1f))
    motion.records(listOf(transition(SID.OPACITY, delay = -50f)), 10.0)
    paint(SID.OPACITY, num(0f))
    sample(10.0)
    assertEquals(0.75f, opacity()!!, 1e-6f)
    assertEquals(Wake.NEVER, sample(10.15))
  }

  @Test
  fun aNewTargetInFlightStartsFromWhereItIs() {
    paint(SID.OPACITY, num(1f))
    motion.records(listOf(transition(SID.OPACITY)), 10.0)
    paint(SID.OPACITY, num(0f))
    sample(10.05)
    assertEquals(0.75f, opacity()!!, 1e-6f)
    // Back before it arrives: the engine sends the shortened reversal; it starts at 0.75.
    motion.records(listOf(transition(SID.OPACITY, duration = 50f)), 10.05)
    paint(SID.OPACITY, num(1f))
    sample(10.05)
    assertEquals(0.75f, opacity()!!, 1e-6f)
    sample(10.075)
    assertEquals(0.875f, opacity()!!, 1e-6f)
    assertEquals(Wake.NEVER, sample(10.101))
  }

  @Test
  fun aCancelShowsTheModelAtOnce() {
    paint(SID.OPACITY, num(1f))
    motion.records(listOf(transition(SID.OPACITY)), 10.0)
    paint(SID.OPACITY, num(0f))
    sample(10.05)
    motion.records(listOf(MotionRecord.Cancel(SID.OPACITY)), 10.06)
    assertEquals(Wake.NEVER, sample(10.06))
    assertNull(opacity())
    assertTrue(motion.isEmpty)
  }

  @Test
  fun aCancelThenATransitionInOneBatchStartsFromTheModel() {
    paint(SID.OPACITY, num(1f))
    motion.records(listOf(transition(SID.OPACITY)), 10.0)
    paint(SID.OPACITY, num(0f))
    sample(10.1)
    motion.records(listOf(MotionRecord.Cancel(SID.OPACITY), transition(SID.OPACITY)), 10.1)
    paint(SID.OPACITY, num(1f))
    sample(10.1)
    assertEquals(0f, opacity()!!, 1e-6f)
  }

  @Test
  fun aPaintRecordUnderARunningTransitionMovesItsEnd() {
    paint(SID.OPACITY, num(0f))
    motion.records(listOf(transition(SID.OPACITY)), 10.0)
    paint(SID.OPACITY, num(1f))
    sample(10.1)
    assertEquals(0.5f, opacity()!!, 1e-6f)
    // The value under it changes with no record (a used value that follows the box).
    paint(SID.OPACITY, num(0.5f))
    sample(10.1)
    assertEquals(0.25f, opacity()!!, 1e-6f)
  }

  @Test
  fun anExplicitStartIsUsedAndNotSetIsTheViewsOwn() {
    // @starting-style: nothing was on screen.
    motion.records(listOf(transition(SID.OPACITY, from = num(0f))), 10.0)
    paint(SID.OPACITY, num(1f))
    sample(10.0)
    assertEquals(0f, opacity())
    // An explicit start that is "not set" is the view's own value: 1 for an opacity.
    motion.records(listOf(transition(SID.OPACITY, from = StyleValue.Null)), 20.0)
    paint(SID.OPACITY, num(0f))
    sample(20.1)
    assertEquals(0.5f, opacity()!!, 1e-6f)
    // A model that is not set, too: opacity declared no more goes back to 1.
    paint(SID.OPACITY, num(0f))
    sample(21.0)
    motion.records(listOf(transition(SID.OPACITY)), 30.0)
    host.model.remove(SID.OPACITY)
    sample(30.05)
    assertEquals(0.25f, opacity()!!, 1e-6f)
  }

  @Test
  fun stylesTransitionSideBySideWithTheirOwnTimes() {
    paint(SID.OPACITY, num(1f))
    motion.records(listOf(transition(SID.OPACITY, duration = 100f), transition(SID.TRANSLATE, duration = 400f)), 10.0)
    paint(SID.OPACITY, num(0f))
    paint(SID.TRANSLATE, translate(100f))
    assertEquals(Wake.FRAMES, sample(10.2))
    assertNull(opacity(), "the short one is over")
    assertEquals(translate(50f), shown[SID.TRANSLATE])
    assertEquals(setOf(SID.TRANSLATE), motion.transitioning)
  }

  @Test
  fun aSpringKeepsEachComponentsSpeed() {
    val spring = MotionCurve.Spring(157.9f, 25.1f, 900f)
    // At rest and with the engine's start velocity on x only: x is further at the same moment.
    motion.records(listOf(transition(SID.TRANSLATE, duration = 500f, curve = spring, velocity = listOf(300f, 0f, 0f))), 10.0)
    paint(SID.TRANSLATE, translate(100f, 100f))
    sample(10.05)
    val f = (shown[SID.TRANSLATE] as StyleValue.Transform3).functions[0]
    assertTrue(f.args[0] > f.args[1] + 5f, "${f.args}")
    assertTrue(f.args[1] > 0f)
    // At its settle time it is over.
    assertEquals(Wake.NEVER, sample(10.9))
    assertTrue(shown.isEmpty())
  }

  @Test
  fun valuesWithNothingBetweenSwitchAtTheMiddle() {
    paint(SID.MIX_BLEND_MODE, StyleValue.Keyword(0))
    motion.records(listOf(transition(SID.MIX_BLEND_MODE, from = StyleValue.Keyword(0))), 10.0)
    paint(SID.MIX_BLEND_MODE, StyleValue.Keyword(3))
    sample(10.09)
    assertEquals(StyleValue.Keyword(0), shown[SID.MIX_BLEND_MODE])
    sample(10.11)
    assertEquals(StyleValue.Keyword(3), shown[SID.MIX_BLEND_MODE])
  }

  // Keyframe animations

  @Test
  fun anAnimationRunsFromWhereTheEngineSaysItIs() {
    paint(SID.OPACITY, num(1f))
    motion.records(listOf(MotionRecord.Animations(listOf(animation(1, listOf(fade()), elapsed = 250f)))), 10.0)
    assertEquals(Wake.FRAMES, sample(10.0))
    assertEquals(0.75f, opacity()!!, 1e-6f)
    sample(10.5)
    assertEquals(0.25f, opacity()!!, 1e-6f)
    // Over without a fill: the model shows, but the animation stays in the list until the engine says.
    assertEquals(Wake.NEVER, sample(10.75))
    assertNull(opacity())
    assertFalse(motion.isEmpty)
    motion.records(listOf(MotionRecord.Animations(emptyList())), 11.0)
    assertTrue(motion.isEmpty)
  }

  @Test
  fun aPausedAnimationHoldsItsPlaceAndAsksForNoTime() {
    val list = listOf(animation(1, listOf(fade()), paused = true, elapsed = 400f))
    motion.records(listOf(MotionRecord.Animations(list)), 10.0)
    assertEquals(Wake.NEVER, sample(10.0))
    assertEquals(0.6f, opacity()!!, 1e-6f)
    assertEquals(Wake.NEVER, sample(25.0))
    assertEquals(0.6f, opacity()!!, 1e-6f)
    // Resumed: the engine sends the list again, with where it is.
    motion.records(listOf(MotionRecord.Animations(listOf(animation(1, listOf(fade()), elapsed = 400f)))), 30.0)
    assertEquals(Wake.FRAMES, sample(30.1))
    assertEquals(0.5f, opacity()!!, 1e-6f)
  }

  @Test
  fun aNegativeDelayAndAPauseShowAnExactMoment() {
    // The way a page freezes an animation at a time: delay −300 ms, paused, nothing elapsed.
    val list = listOf(animation(1, listOf(fade()), delay = -300f, paused = true, elapsed = 0f))
    motion.records(listOf(MotionRecord.Animations(list)), 10.0)
    sample(10.0)
    assertEquals(0.7f, opacity()!!, 1e-6f)
  }

  @Test
  fun fillsAndDelays() {
    // Before its delay: nothing without a backwards fill, the first frame with one; a wake at the delay's end.
    motion.records(listOf(MotionRecord.Animations(listOf(animation(1, listOf(fade(0.2f, 0.8f)), delay = 500f)))), 10.0)
    assertEquals(10.5, sample(10.1), 1e-9)
    assertNull(opacity())
    motion.records(listOf(MotionRecord.Animations(listOf(animation(2, listOf(fade(0.2f, 0.8f)), delay = 500f, fill = 2)))), 10.0)
    assertEquals(10.5, sample(10.1), 1e-9)
    assertEquals(0.2f, opacity())
    assertEquals(Wake.FRAMES, sample(11.0))
    assertEquals(0.5f, opacity()!!, 1e-6f)
    assertEquals(Wake.NEVER, sample(11.6))
    assertNull(opacity(), "backwards does not fill forwards")
    // Forwards: the end value stays.
    motion.records(listOf(MotionRecord.Animations(listOf(animation(3, listOf(fade(0.2f, 0.8f)), fill = 1)))), 20.0)
    assertEquals(Wake.NEVER, sample(25.0))
    assertEquals(0.8f, opacity())
  }

  @Test
  fun directionsAndIterations() {
    val alternate = animation(1, listOf(fade(0f, 1f)), iterations = -1f, direction = 2)
    motion.records(listOf(MotionRecord.Animations(listOf(alternate))), 10.0)
    sample(10.25)
    assertEquals(0.25f, opacity()!!, 1e-6f)
    // The second iteration runs back.
    assertEquals(Wake.FRAMES, sample(11.25))
    assertEquals(0.75f, opacity()!!, 1e-6f)
    assertEquals(Wake.FRAMES, sample(1010.5), "an infinite animation keeps asking for frames")
    // Reversed, two and a half iterations, filling forwards: it ends half-way through a reversed run.
    val reversed = animation(2, listOf(fade(0f, 1f)), iterations = 2.5f, direction = 1, fill = 1)
    motion.records(listOf(MotionRecord.Animations(listOf(reversed))), 20.0)
    sample(20.25)
    assertEquals(0.75f, opacity()!!, 1e-6f)
    assertEquals(Wake.NEVER, sample(30.0))
    assertEquals(0.5f, opacity()!!, 1e-6f)
  }

  @Test
  fun aKeyFrameWithoutAValueTakesWhatIsUnderTheAnimation() {
    paint(SID.OPACITY, num(0.4f))
    motion.records(listOf(MotionRecord.Animations(listOf(animation(1, listOf(fade(null, 1f)))))), 10.0)
    sample(10.5)
    assertEquals(0.7f, opacity()!!, 1e-6f)
    // The value under it changes while it runs: the implicit frame follows.
    paint(SID.OPACITY, num(0f))
    sample(10.5)
    assertEquals(0.5f, opacity()!!, 1e-6f)
  }

  @Test
  fun aLaterAnimationWinsAndEachTransformPropertyHasItsOwn() {
    val turn = TrackSpec(SID.ROTATE, listOf(frame(0f, rotate(0f)), frame(1f, rotate(360f))))
    val hop = TrackSpec(SID.TRANSLATE, listOf(frame(0f, translate(0f)), frame(0.5f, translate(0f, -40f)), frame(1f, translate(0f))))
    val list =
      listOf(
        animation(1, listOf(fade(1f, 0f), turn), duration = 2000f, iterations = -1f),
        animation(2, listOf(hop, fade(0f, 1f)), duration = 500f, iterations = -1f),
      )
    motion.records(listOf(MotionRecord.Animations(list)), 10.0)
    sample(10.125)
    // Two animations set opacity: the later one in the list shows.
    assertEquals(0.25f, opacity()!!, 1e-6f)
    // Each transform property is where its own animation is.
    assertEquals(rotate(22.5f), shown[SID.ROTATE])
    assertEquals(translate(0f, -20f), shown[SID.TRANSLATE])
  }

  @Test
  fun anAnimationShowsOverATransitionAndTheTransitionGoesOnUnderIt() {
    paint(SID.OPACITY, num(1f))
    motion.records(listOf(transition(SID.OPACITY, duration = 1000f)), 10.0)
    paint(SID.OPACITY, num(0f))
    val list = listOf(animation(1, listOf(fade(null, 1f)), duration = 400f))
    motion.records(listOf(MotionRecord.Animations(list)), 10.0)
    sample(10.2)
    // Under the animation the transition is at 0.8; the animation goes from there to 1.
    assertEquals(0.9f, opacity()!!, 1e-6f)
    sample(10.5)
    assertEquals(0.5f, opacity()!!, 1e-6f)
  }

  @Test
  fun aTransitionStartsFromTheValueOfAnAnimationThatLeavesInTheSameBatch() {
    paint(SID.OPACITY, num(1f))
    motion.records(listOf(MotionRecord.Animations(listOf(animation(1, listOf(fade(1f, 0f)))))), 10.0)
    sample(10.5)
    assertEquals(0.5f, opacity()!!, 1e-6f)
    // The animation's name is removed and the style transitions: from what was on screen.
    motion.records(listOf(transition(SID.OPACITY), MotionRecord.Animations(emptyList())), 10.5)
    sample(10.5)
    assertEquals(0.5f, opacity()!!, 1e-6f)
    sample(10.6)
    assertEquals(0.75f, opacity()!!, 1e-6f)
  }

  @Test
  fun aStepsSegmentAndASegmentOfItsOwnEasing() {
    val steps = MotionCurve.Steps(4, 1)
    val track = TrackSpec(SID.OPACITY, listOf(frame(0f, num(0f), steps), frame(0.5f, num(1f), MotionCurve.EASE), frame(1f, num(0f))))
    motion.records(listOf(MotionRecord.Animations(listOf(animation(1, listOf(track))))), 10.0)
    sample(10.2)
    // 40 % of the first half in four steps, jump-end: the first step.
    assertEquals(0.25f, opacity()!!, 1e-6f)
    sample(10.75)
    // Half of the second segment along `ease`: 0.8024 of the way down.
    assertEquals(1f - 0.8024f, opacity()!!, 5e-4f)
  }

  @Test
  fun colorsAndValuesWithNothingBetweenInKeyFrames() {
    val tint = TrackSpec(SID.BACKGROUND_COLOR, listOf(frame(0f, StyleValue.Rgba(255, 0, 0, 255)), frame(1f, StyleValue.Rgba(0, 0, 255, 255))))
    val blend = TrackSpec(SID.MIX_BLEND_MODE, listOf(frame(0f, StyleValue.Keyword(1)), frame(1f, StyleValue.Keyword(2))))
    motion.records(listOf(MotionRecord.Animations(listOf(animation(1, listOf(tint, blend))))), 10.0)
    sample(10.25)
    assertEquals(StyleValue.Rgba(191, 0, 64, 255), shown[SID.BACKGROUND_COLOR])
    assertEquals(StyleValue.Keyword(1), shown[SID.MIX_BLEND_MODE])
    sample(10.75)
    assertEquals(StyleValue.Keyword(2), shown[SID.MIX_BLEND_MODE])
  }

  @Test
  fun primitivePackedArgbModelTransitionsRoundTrip() {
    fun unpack(argb: Int) = StyleValue.Rgba((argb shr 16) and 0xFF, (argb shr 8) and 0xFF, argb and 0xFF, (argb ushr 24) and 0xFF)
    val startArgb = (255 shl 24) or (200 shl 16) or (100 shl 8) or 40
    val endArgb = (128 shl 24) or (20 shl 16) or (60 shl 8) or 220
    paint(SID.BACKGROUND_COLOR, unpack(startArgb))
    paint(SID.COLOR, unpack(startArgb))
    motion.records(listOf(transition(SID.BACKGROUND_COLOR), transition(SID.COLOR)), 10.0)
    paint(SID.BACKGROUND_COLOR, unpack(endArgb))
    paint(SID.COLOR, unpack(endArgb))
    sample(10.0)
    assertEquals(StyleValue.Rgba(200, 100, 40, 255), shown[SID.BACKGROUND_COLOR])
    assertEquals(StyleValue.Rgba(200, 100, 40, 255), shown[SID.COLOR])
    sample(10.1)
    assertEquals(shown[SID.BACKGROUND_COLOR], shown[SID.COLOR])
    assertEquals(Wake.NEVER, sample(10.25))
    assertTrue(motion.isEmpty)
  }
}
