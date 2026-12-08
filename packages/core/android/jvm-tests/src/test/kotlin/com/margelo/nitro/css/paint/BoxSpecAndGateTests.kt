// JVM tests for BoxSpec.imageGenerations equality (B1) and CacheStabilityGate warm-up behavior (M2).

package com.margelo.nitro.css.paint

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertTrue

class BoxSpecAndGateTests {
  private fun boxSpec(imageGenerations: List<Int>): BoxSpec {
    val imgLayer = Layer(LayerImage.Image(0L), tile = Frame(0f, 0f, 48f, 24f))
    return BoxSpec(
      density = 2.0f,
      widths = listOf(0.0, 0.0, 0.0, 0.0),
      radii = List(4) { CornerRadius.ZERO },
      continuous = false,
      clipPlatform = false,
      background = null,
      borderStyles = intArrayOf(0, 0, 0, 0),
      borderColors = intArrayOf(0, 0, 0, 0),
      shadows = emptyList(),
      shadowColors = IntArray(0),
      layers = listOf(imgLayer),
      layerStops = listOf(emptyList()),
      imageGenerations = imageGenerations,
    )
  }

  @Test
  fun boxSpecTracksImageGenerationsSoAsyncBackgroundImagesRepaint() {
    val pending = boxSpec(listOf(-1))
    val pendingSame = boxSpec(listOf(-1))
    val loaded1 = boxSpec(listOf(1))
    val loaded2 = boxSpec(listOf(2))

    assertEquals(pending, pendingSame)
    assertEquals(pending.hashCode(), pendingSame.hashCode())
    assertNotEquals(pending, loaded1)
    assertNotEquals(loaded1, loaded2)
  }

  @Test
  fun cacheStabilityGateRequiresStableKeyAndBlocksAnimatingKeys() {
    val gate = CacheStabilityGate<String>(minStableDraws = 2, minStableMs = 120L)

    // Initial key on mount bakes immediately (no live draw + mid-Fade bake on static screen open).
    assertTrue(gate.record("k1", 0L))
    assertTrue(gate.record("k1", 16L))

    // First frame of a resize / key animation immediately rejects caching (prevents LRU thrashing).
    assertFalse(gate.record("k2", 48L))
    // Rapidly changing keys (60 fps animation) never pass the gate.
    for (frame in 3..30) {
      assertFalse(gate.record("k$frame", frame * 16L), "animating key k$frame must not cache")
    }

    // Once the animation settles on the final key, a second draw (or >= 120ms later) passes.
    assertFalse(gate.record("final", 500L))
    assertTrue(gate.record("final", 620L))

    // Reset restores initial-mount fast path, while a subsequent key change still requires warm-up.
    gate.reset()
    assertTrue(gate.record("fresh", 700L))
    assertFalse(gate.record("changed", 716L))
    assertTrue(gate.record("changed", 732L))
  }

  @Test
  fun cacheStabilityGateHonorsBothDrawCountAndTimeThreshold() {
    val gate = CacheStabilityGate<String>(minStableDraws = 3, minStableMs = 120L)
    assertTrue(gate.record("init", 0L))

    // Key change requires minStableDraws (3) or minStableMs (120).
    assertFalse(gate.record("a", 100L))
    // 2nd draw after only 16 ms: below minStableDraws (3) and below minStableMs (120).
    assertFalse(gate.record("a", 116L))
    // 3rd draw at 32 ms: meets minStableDraws (3).
    assertTrue(gate.record("a", 132L))

    // Switching key resets; a single subsequent draw after >= 120 ms meets minStableMs.
    assertFalse(gate.record("b", 200L))
    assertTrue(gate.record("b", 320L))
  }
}
