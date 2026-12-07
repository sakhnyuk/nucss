// The nine-slice plan of a blurred outer box-shadow (paint/ShadowSlices.kt): the corners stay one
// to one, the straight edges are two blur margins and one pixel, a box that changes size keeps its
// mask, and a shape too small for two cuts is one bitmap.

package com.margelo.nitro.css.paint

import kotlin.math.abs
import kotlin.math.ceil
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ShadowSlicesTests {
  private fun shape(left: Float, top: Float, w: Float, h: Float, radius: Double, continuous: Boolean = false) =
    ShadowShape(left, top, left + w, top + h, List(4) { CornerRadius(radius) }, continuous)

  /** The effect bounds for `shape` at `sigma`: the shape grown by 4σ, rounded out. */
  private fun pixels(s: ShadowShape, sigma: Float): IntArray {
    val margin = ceil(4f * sigma).toInt()
    return intArrayOf(
      kotlin.math.floor(s.left).toInt() - margin,
      kotlin.math.floor(s.top).toInt() - margin,
      kotlin.math.ceil(s.right).toInt() + margin,
      kotlin.math.ceil(s.bottom).toInt() + margin,
    )
  }

  private fun slices(s: ShadowShape, sigma: Float): ShadowSlices {
    val p = pixels(s, sigma)
    return assertNotNull(ShadowSlices.of(s, p[0], p[1], p[2], p[3], ceil(4f * sigma).toInt() + 2))
  }

  private fun near(expected: Float, actual: Float, tolerance: Float = 0.01f) =
    assertTrue(abs(expected - actual) <= tolerance, "expected $expected, got $actual")

  @Test
  fun aBoxsCornersAreOneToOneAndItsStraightEdgesStretchFromOnePixel() {
    val s = slices(shape(0f, 0f, 400f, 250f, 20.0), 4f)
    // The left slice is the corner, the blur's 16 px and two more; the middle one pixel.
    assertEquals(109, s.sourceWidth)
    assertEquals(109, s.sourceHeight)
    assertEquals(listOf(0, 54, 55, 109), s.sourceX.toList())
    assertEquals(listOf(0, 54, 378, 432), s.destX.toList())
    assertEquals(listOf(0, 54, 55, 109), s.sourceY.toList())
    assertEquals(listOf(0, 54, 228, 282), s.destY.toList())
    // The squeezed shape keeps the 16 px blur margin at its sides and has 2·18 + 1 px of straight edge.
    near(16f, s.shape.left)
    near(16f, s.shape.top)
    near(93f, s.shape.right)
    near(93f, s.shape.bottom)
    near(37f, s.shape.right - s.shape.left - 40f)
  }

  @Test
  fun aBoxThatChangesSizeKeepsItsMask() {
    val small = slices(shape(0f, 0f, 400f, 250f, 20.0), 4f)
    val large = slices(shape(0f, 0f, 700f, 500f, 20.0), 4f)
    assertEquals(109, small.sourceWidth)
    assertEquals(109, large.sourceWidth)
    assertEquals(small.key(8f), large.key(8f))
  }

  @Test
  fun anotherRadiusOrBlurIsAnotherMask() {
    val base = slices(shape(0f, 0f, 400f, 250f, 20.0), 4f).key(8f)
    assertNotEquals(base, slices(shape(0f, 0f, 400f, 250f, 24.0), 4f).key(8f))
    assertNotEquals(base, slices(shape(0f, 0f, 400f, 250f, 20.0), 6f).key(8f))
    assertNotEquals(base, slices(shape(0f, 0f, 400f, 250f, 20.0), 4f).key(10f))
  }

  @Test
  fun aShapeTooSmallForTwoCutsIsOneBitmap() {
    val s = slices(shape(0f, 0f, 30f, 30f, 20.0), 4f)
    assertEquals(62, s.sourceWidth)
    assertEquals(62, s.sourceHeight)
    assertEquals(listOf(0, 62), s.sourceX.toList())
    assertEquals(listOf(0, 62), s.destX.toList())
    near(16f, s.shape.left)
    near(46f, s.shape.right)
  }

  @Test
  fun aContinuousCornerKeepsItsPath() {
    val p = pixels(shape(0f, 0f, 400f, 250f, 20.0), 4f)
    assertNull(ShadowSlices.of(shape(0f, 0f, 400f, 250f, 20.0, continuous = true), p[0], p[1], p[2], p[3], 18))
  }

  @Test
  fun ellipticalRadiiCutAtTheLargestOfTheirSide() {
    val radii = listOf(
      CornerRadius(10.0, 4.0),
      CornerRadius(30.0, 8.0),
      CornerRadius(20.0, 12.0),
      CornerRadius(5.0, 6.0),
    )
    val s = ShadowShape(0f, 0f, 100f, 100f, radii, false)
    val slices = assertNotNull(ShadowSlices.of(s, 0, 0, 100, 100, 2))
    // left = max(tl.x, bl.x) + 2 = 12; right = max(tr.x, br.x) + 2 = 32.
    assertEquals(listOf(0, 12, 13, 45), slices.sourceX.toList())
    assertEquals(listOf(0, 12, 68, 100), slices.destX.toList())
    // top = max(tl.y, tr.y) + 2 = 10; bottom = max(br.y, bl.y) + 2 = 14.
    assertEquals(listOf(0, 10, 11, 25), slices.sourceY.toList())
    assertEquals(listOf(0, 10, 86, 100), slices.destY.toList())
  }

  @Test
  fun aMaskBiggerThanTheCacheBudgetIsNotKept() {
    val card = slices(shape(0f, 0f, 400f, 250f, 20.0), 4f)
    assertTrue(card.bytes < SHADOW_MASK_BYTES)
    val huge = slices(shape(0f, 0f, 400f, 250f, 20.0), 200f)
    assertTrue(huge.bytes > SHADOW_MASK_BYTES, "a ${huge.sourceWidth}×${huge.sourceHeight} mask is ${huge.bytes} bytes")
  }

  @Test
  fun theShadowShapeGrowsWithTheSpreadAndKeepsSquareCorners() {
    val g = BoxGeometry(100.0, 50.0, radii = listOf(CornerRadius(10.0), CornerRadius.ZERO, CornerRadius(10.0), CornerRadius.ZERO))
    val shadow = Shadow(x = 3f, y = 4f, blur = 8f, spread = 2f, inset = false, color = StyleValue.Rgba(0, 0, 0, 255))
    val s = ShadowPaths.shape(g, shadow, continuous = false, scale = 2.0)
    near(2f, s.left)
    near(4f, s.top)
    near(210f, s.right)
    near(112f, s.bottom)
    near(24f, s.radii[0].x.toFloat())
    near(24f, s.radii[0].y.toFloat())
    assertTrue(s.radii[1].isZero)
    assertTrue(s.radii[3].isZero)
  }
}
