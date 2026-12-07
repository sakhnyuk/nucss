// The motion records of one view (crates/css-motion/src/wire.rs): what the engine decided about
// its transitions and animations, read immediately before the paint batch they belong to.
//
//   batch  = record*
//   record = kind:u8 length:u32 payload[length]
//
// A record of a kind this reader doesn't know is skipped by its length. The Kotlin twin of
// ios/Motion/MotionRecords.swift; checked against the bytes Rust writes
// (crates/css-motion/tests/vectors). Platform-independent: Kotlin stdlib and java.* only.

package com.margelo.nitro.css.motion

import com.margelo.nitro.css.paint.ByteCursor
import com.margelo.nitro.css.paint.ReadError
import com.margelo.nitro.css.paint.StyleValue
import com.margelo.nitro.css.paint.StyleValueReader
import java.nio.ByteBuffer
import java.nio.ByteOrder

/** A point of `linear()`. */
internal data class LinearPoint(val input: Float, val output: Float)

/** An easing as the engine sends it. */
internal sealed class MotionCurve {
  /** A cubic Bézier through (0, 0) and (1, 1): the CSS keywords and `cubic-bezier()`. */
  data class Cubic(val x1: Float, val y1: Float, val x2: Float, val y2: Float) : MotionCurve()

  /** `steps(count, position)`: 0 jump-start, 1 jump-end, 2 jump-none, 3 jump-both. */
  data class Steps(val count: Int, val position: Int) : MotionCurve()

  /** `linear()` points; also a spring segment of a keyframe animation, sampled by the engine. */
  data class Points(val points: List<LinearPoint>) : MotionCurve()

  /** A spring of mass 1, at rest after `settle` ms (a transition's easing only). */
  data class Spring(val stiffness: Float, val damping: Float, val settle: Float) : MotionCurve()

  companion object {
    val EASE = Cubic(0.25f, 0.1f, 0.25f, 1f)
  }
}

/** One style starts a transition with the paint that follows. */
internal data class TransitionSpec(
  val style: Int,
  /** ms. */
  val duration: Float,
  /** ms; negative: it starts that far in. */
  val delay: Float,
  val curve: MotionCurve,
  /** Where it starts when nothing is on screen (`@starting-style`); `null`: the value shown. */
  val from: StyleValue?,
  /** The start velocity of each component, units per second; empty: at rest. */
  val velocity: List<Float>,
)

/** A key frame of one style of an animation. */
internal data class KeyframeSpec(
  val offset: Float,
  /** The easing of the segment that starts here. */
  val curve: MotionCurve,
  /** `null`: the value under the animation. */
  val value: StyleValue?,
)

internal data class TrackSpec(val style: Int, val frames: List<KeyframeSpec>)

/** One keyframe animation of a view. */
internal data class AnimationSpec(
  val id: Long,
  val name: String,
  /** One iteration, ms. */
  val duration: Float,
  val delay: Float,
  /** −1 is `infinite`. */
  val iterations: Float,
  /** `normal` 0, `reverse` 1, `alternate` 2, `alternate-reverse` 3. */
  val direction: Int,
  /** `none` 0, `forwards` 1, `backwards` 2, `both` 3. */
  val fill: Int,
  val paused: Boolean,
  /** ms into its time (delay included) when the record was made. */
  val elapsed: Float,
  val curve: MotionCurve,
  val tracks: List<TrackSpec>,
)

internal sealed class MotionRecord {
  data class Transition(val spec: TransitionSpec) : MotionRecord()

  data class Cancel(val style: Int) : MotionRecord()

  data class Animations(val list: List<AnimationSpec>) : MotionRecord()
}

/** What [readMotion] read: the records before the batch stopped being readable, and why it stopped. */
internal data class ReadMotion(val records: List<MotionRecord>, val error: String?)

internal object MotionKind {
  const val TRANSITION = 1
  const val CANCEL = 2
  const val ANIMATIONS = 3
}

/**
 * The records of a batch, from the buffer's position to its limit (the buffer's own position is
 * not moved). A truncated or malformed record ends the reading with what was read before it; a
 * record of an unknown kind is skipped.
 */
internal fun readMotion(bytes: ByteBuffer): ReadMotion {
  val base = bytes.duplicate().order(ByteOrder.LITTLE_ENDIAN)
  val out = ArrayList<MotionRecord>()
  var at = base.position()
  val end = base.limit()
  while (end - at >= 5) {
    val kind = base.get(at).toInt() and 0xFF
    val length = base.getInt(at + 1).toLong() and 0xFFFF_FFFFL
    val start = at + 5
    if (length > (end - start).toLong()) return ReadMotion(out, "a motion record runs past its batch")
    val payload = base.duplicate()
    payload.limit(start + length.toInt())
    payload.position(start)
    val c = ByteCursor(payload)
    try {
      when (kind) {
        MotionKind.TRANSITION -> out.add(MotionRecord.Transition(transition(c)))
        MotionKind.CANCEL -> out.add(MotionRecord.Cancel(c.u16()))
        MotionKind.ANIMATIONS -> {
          val count = c.u16()
          val list = ArrayList<AnimationSpec>(minOf(count, c.remaining))
          repeat(count) { list.add(animation(c)) }
          out.add(MotionRecord.Animations(list))
        }
        else -> {}
      }
    } catch (e: ReadError) {
      return ReadMotion(out, "a motion record of kind $kind stopped at $e")
    }
    at = start + length.toInt()
  }
  if (at != end) return ReadMotion(out, "a motion batch ends inside a record's header")
  return ReadMotion(out, null)
}

private fun curve(c: ByteCursor): MotionCurve =
  when (val tag = c.u8()) {
    0 -> MotionCurve.Cubic(c.f32(), c.f32(), c.f32(), c.f32())
    1 -> {
      val count = c.u16()
      MotionCurve.Steps(count, c.u8())
    }
    2 -> {
      val n = c.u8()
      if (n * 8 > c.remaining) throw ReadError.Truncated
      val points = ArrayList<LinearPoint>(n)
      repeat(n) { points.add(LinearPoint(c.f32(), c.f32())) }
      MotionCurve.Points(points)
    }
    3 -> MotionCurve.Spring(c.f32(), c.f32(), c.f32())
    else -> throw ReadError.UnknownTag(tag)
  }

private fun transition(c: ByteCursor): TransitionSpec {
  val style = c.u16()
  val duration = c.f32()
  val delay = c.f32()
  val easing = curve(c)
  val flags = c.u8()
  val from = if (flags and 1 != 0) StyleValueReader.styleValue(c) else null
  val velocity = ArrayList<Float>()
  if (flags and 2 != 0) {
    val n = c.u8()
    if (n * 4 > c.remaining) throw ReadError.Truncated
    repeat(n) { velocity.add(c.f32()) }
  }
  return TransitionSpec(style, duration, delay, easing, from, velocity)
}

private fun animation(c: ByteCursor): AnimationSpec {
  val id = c.u32()
  val name = shortString(c)
  val duration = c.f32()
  val delay = c.f32()
  val iterations = c.f32()
  val direction = c.u8()
  val fill = c.u8()
  val paused = c.u8() != 0
  val elapsed = c.f32()
  val easing = curve(c)
  val trackCount = c.u16()
  val tracks = ArrayList<TrackSpec>(minOf(trackCount, c.remaining))
  repeat(trackCount) {
    val style = c.u16()
    val frameCount = c.u16()
    val frames = ArrayList<KeyframeSpec>(minOf(frameCount, c.remaining))
    repeat(frameCount) {
      val offset = c.f32()
      val frameCurve = curve(c)
      val value = if (c.u8() != 0) StyleValueReader.styleValue(c) else null
      frames.add(KeyframeSpec(offset, frameCurve, value))
    }
    tracks.add(TrackSpec(style, frames))
  }
  return AnimationSpec(id, name, duration, delay, iterations, direction, fill, paused, elapsed, easing, tracks)
}

/** A string with a `u16` length (an animation's name). */
private fun shortString(c: ByteCursor): String {
  val n = c.u16()
  if (n > c.remaining) throw ReadError.Truncated
  val bytes = ByteArray(n) { c.u8().toByte() }
  return String(bytes, Charsets.UTF_8)
}
