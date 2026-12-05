// The animator's reader, curves and timing model against the vectors Rust writes
// (crates/css-motion/tests/vectors.rs, where the text forms are described): the bytes of
// `wire::encode` with what they decode to, `sample::curve` and the spring on a grid, `sample::at`
// and `sample::segment` on a grid.

package com.margelo.nitro.css.motion

import com.margelo.nitro.css.paint.ByteCursor
import com.margelo.nitro.css.paint.StyleValue
import com.margelo.nitro.css.paint.StyleValueReader
import java.io.File
import java.nio.ByteBuffer
import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import kotlin.test.fail

internal val motionVectors: File by lazy {
  File(System.getProperty("nuc.motion.vectors") ?: error("no nuc.motion.vectors"))
}

internal fun parseCurve(text: String): MotionCurve {
  val (kind, rest) = text.split(":", limit = 2).let { it[0] to it.getOrElse(1) { "" } }
  val n = if (rest.isEmpty()) emptyList() else rest.split(",", ";").map { it.toFloat() }
  return when (kind) {
    "cubic" -> MotionCurve.Cubic(n[0], n[1], n[2], n[3])
    "steps" -> MotionCurve.Steps(n[0].toInt(), n[1].toInt())
    "points" -> MotionCurve.Points(n.chunked(2).map { LinearPoint(it[0], it[1]) })
    "spring" -> MotionCurve.Spring(n[0], n[1], n[2])
    else -> error("an unknown curve: $text")
  }
}

private fun parseValue(text: String): StyleValue? {
  if (text == "-") return null
  val bytes = ByteArray(text.length / 2) { text.substring(it * 2, it * 2 + 2).toInt(16).toByte() }
  val c = ByteCursor(ByteBuffer.wrap(bytes))
  val v = StyleValueReader.styleValue(c)
  assertEquals(0, c.remaining, "a value's bytes are read whole")
  return v
}

/** The records a `.txt` vector describes. */
private fun parseRecords(text: String): List<MotionRecord> {
  val lines = text.lines().filter { it.isNotEmpty() }
  val out = ArrayList<MotionRecord>()
  var i = 0
  while (i < lines.size) {
    val f = lines[i++].split(" ")
    when (f[0]) {
      "transition" ->
        out.add(
          MotionRecord.Transition(
            TransitionSpec(
              style = f[1].toInt(), duration = f[2].toFloat(), delay = f[3].toFloat(), curve = parseCurve(f[4]),
              from = parseValue(f[5]), velocity = if (f[6] == "-") emptyList() else f[6].split(",").map { it.toFloat() },
            ),
          ),
        )
      "cancel" -> out.add(MotionRecord.Cancel(f[1].toInt()))
      "animations" -> {
        val list = ArrayList<AnimationSpec>()
        repeat(f[1].toInt()) {
          val a = lines[i++].split(" ")
          assertEquals("animation", a[0])
          val tracks = ArrayList<TrackSpec>()
          repeat(a[11].toInt()) {
            val t = lines[i++].split(" ")
            assertEquals("track", t[0])
            val frames = ArrayList<KeyframeSpec>()
            repeat(t[2].toInt()) {
              val k = lines[i++].split(" ")
              assertEquals("frame", k[0])
              frames.add(KeyframeSpec(k[1].toFloat(), parseCurve(k[2]), parseValue(k[3])))
            }
            tracks.add(TrackSpec(t[1].toInt(), frames))
          }
          list.add(
            AnimationSpec(
              id = a[1].toLong(), name = a[2], duration = a[3].toFloat(), delay = a[4].toFloat(),
              iterations = a[5].toFloat(), direction = a[6].toInt(), fill = a[7].toInt(), paused = a[8] == "1",
              elapsed = a[9].toFloat(), curve = parseCurve(a[10]), tracks = tracks,
            ),
          )
        }
        out.add(MotionRecord.Animations(list))
      }
      else -> error("an unknown line: ${lines[i - 1]}")
    }
  }
  return out
}

class MotionVectorsTests {
  private val batches: List<File>
    get() = (motionVectors.listFiles() ?: emptyArray()).filter { it.name.startsWith("records-") && it.name.endsWith(".bin") }.sortedBy { it.name }

  @Test
  fun recordsReadAsRustWroteThem() {
    assertTrue(batches.size >= 5, "no record vectors at ${motionVectors.path}")
    var records = 0
    for (bin in batches) {
      val want = parseRecords(File(motionVectors, bin.name.replace(".bin", ".txt")).readText())
      val got = readMotion(ByteBuffer.wrap(bin.readBytes()))
      assertNull(got.error, bin.name)
      assertEquals(want, got.records, bin.name)
      records += got.records.size
    }
    assertTrue(records > 20, "$records records")
  }

  @Test
  fun recordsReadFromTheMiddleOfABuffer() {
    // A direct buffer over the engine's bytes may start anywhere: only position … limit is read.
    val bin = batches.first { it.name == "records-mixed.bin" }.readBytes()
    val padded = ByteBuffer.allocate(bin.size + 9)
    padded.position(4)
    padded.put(bin)
    padded.position(4)
    padded.limit(4 + bin.size)
    val got = readMotion(padded)
    assertNull(got.error)
    assertEquals(readMotion(ByteBuffer.wrap(bin)).records, got.records)
    assertEquals(4, padded.position(), "the buffer's own position is not moved")
  }

  @Test
  fun everyCutOfABatchReadsWithoutThrowing() {
    for (bin in batches) {
      val bytes = bin.readBytes()
      val whole = readMotion(ByteBuffer.wrap(bytes)).records
      for (cut in 0 until bytes.size) {
        val got = readMotion(ByteBuffer.wrap(bytes, 0, cut))
        // What a cut batch gives is a prefix of the whole one's records.
        assertTrue(got.records.size <= whole.size, "${bin.name} cut at $cut")
        assertEquals(whole.subList(0, got.records.size), got.records, "${bin.name} cut at $cut")
      }
    }
  }

  @Test
  fun aLengthPastTheBatchIsAnError() {
    val long = ByteBuffer.wrap(byteArrayOf(2, 100, 0, 0, 0, 0, 0))
    val got = readMotion(long)
    assertTrue(got.records.isEmpty())
    assertTrue(got.error != null)
  }

  @Test
  fun curvesAreTheEngines() {
    var curves = 0
    var springs = 0
    var worst = 0.0
    for (line in File(motionVectors, "easing.txt").readLines()) {
      val f = line.split(" ")
      when (f[0]) {
        "curve" -> {
          val got = MotionCurves.ease(parseCurve(f[1]), f[2].toDouble())
          val want = f[3].toDouble()
          if (abs(got - want) > 1e-9) fail("$line: $got")
          curves++
        }
        "spring" -> {
          // The host has the spring as single-precision stiffness and damping.
          val curve = parseCurve(f[4]) as MotionCurve.Spring
          val got = 1.0 - MotionCurves.springDisplacement(curve.stiffness.toDouble(), curve.damping.toDouble(), f[3].toDouble(), f[5].toDouble())
          val want = f[6].toDouble()
          worst = maxOf(worst, abs(got - want))
          if (abs(got - want) > 1e-5) fail("$line: $got")
          springs++
        }
        else -> fail("an unknown line: $line")
      }
    }
    assertTrue(curves > 900 && springs > 300, "$curves curve lines, $springs spring lines")
    println("spring vectors: worst difference $worst")
  }

  @Test
  fun aSpringTransitionEndsAtItsSettleTime() {
    val timing = TransitionTiming(MotionCurve.Spring(157.9f, 18.8f, 800f), durationMs = 500f)
    assertEquals(0.8, timing.seconds, 1e-9)
    assertEquals(0.0, timing.progress(0.0))
    assertEquals(1.0, timing.progress(0.8))
    assertEquals(1.0, timing.progress(3.0))
    val mid = timing.progress(0.2)
    assertTrue(mid > 0.3 && mid < 1.2, "$mid")
    // A start velocity toward the target is further at the same moment.
    assertTrue(timing.progress(0.05, v0 = 4.0) > timing.progress(0.05))
    // Another easing runs for its duration.
    val eased = TransitionTiming(MotionCurve.EASE, durationMs = 200f)
    assertEquals(0.2, eased.seconds, 1e-9)
    assertEquals(0.8024, eased.progress(0.1), 5e-4)
    assertEquals(1.0, TransitionTiming(MotionCurve.EASE, durationMs = 0f).progress(0.0))
  }

  @Test
  fun timingIsTheEngines() {
    var ats = 0
    var segments = 0
    for (line in File(motionVectors, "timing.txt").readLines()) {
      val f = line.split(" ")
      when (f[0]) {
        "at" -> {
          val got = MotionTiming.at(f[1].toFloat(), f[2].toFloat(), f[3].toFloat(), f[4].toInt(), f[5].toInt(), f[6].toDouble())
          assertEquals(f[7].toInt(), got.phase, line)
          val progress = if (f[9] == "-") null else f[9].toDouble()
          if (progress == null) {
            assertNull(got.progress, line)
          } else {
            assertEquals(f[8].toDouble(), got.iteration, 0.0, line)
            assertEquals(progress, got.progress ?: Double.NaN, 1e-12, line)
          }
          ats++
        }
        "segment" -> {
          val frames = f[1].split("|").map { val (offset, curve) = it.split("@"); KeyframeSpec(offset.toFloat(), parseCurve(curve), null) }
          val got = MotionTiming.segment(frames, f[2].toDouble()) ?: fail("no segment: $line")
          assertEquals(f[3].toInt(), got.from, line)
          assertEquals(f[4].toInt(), got.to, line)
          assertEquals(f[5].toDouble(), got.share, 1e-9, line)
          segments++
        }
        else -> fail("an unknown line: $line")
      }
    }
    assertTrue(ats > 4000 && segments > 90, "$ats at lines, $segments segment lines")
    assertNull(MotionTiming.segment(emptyList(), 0.5))
  }
}
