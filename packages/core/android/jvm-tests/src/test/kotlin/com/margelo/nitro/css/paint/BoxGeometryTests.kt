// The geometry of a CSS box (BoxGeometry.kt).
//
// The `BoxGeometryTests` suite of ios/Paint/Tests/BoxGeometryTests.swift. The file's other suite,
// `BoxPathsTests`, is in BoxPaintingTests.kt.

package com.margelo.nitro.css.paint

import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class BoxGeometryTests {
  private fun r(x: Double) = CornerRadius(x)

  private fun r(x: Double, y: Double) = CornerRadius(x, y)

  private val zero = CornerRadius.ZERO

  @Test
  fun radiiThatFitAreKept() {
    val g = BoxGeometry(width = 100.0, height = 100.0, radii = listOf(zero, r(12.0), r(24.0), r(48.0)))
    assertEquals(listOf(zero, r(12.0), r(24.0), r(48.0)), g.radii)
    assertFalse(g.isUniform)
  }

  @Test
  fun radiiThatDontFitScaleTogether() {
    // CSS: `border-radius: 9999px` of a 100 × 40 box is 20 (the smallest ratio, 40 / 19998).
    val g = BoxGeometry(width = 100.0, height = 40.0, radii = List(4) { r(9999.0) })
    for (c in g.radii) {
      assertTrue(abs(c.x - 20) < 1e-9 && abs(c.y - 20) < 1e-9, "$c")
    }
    assertTrue(g.isUniform)
    // Two corners of one side: 80 + 80 on a 100 side → × 0.625 everywhere.
    val h = BoxGeometry(width = 100.0, height = 300.0, radii = listOf(r(80.0), r(80.0), r(10.0), zero))
    assertEquals(listOf(r(50.0), r(50.0), r(6.25), zero), h.radii)
  }

  @Test
  fun aCornerWithOneZeroRadiusIsSquare() {
    val g = BoxGeometry(width = 100.0, height = 100.0, radii = listOf(r(20.0, 0.0), r(10.0), zero, zero))
    assertEquals(zero, g.radii[0])
  }

  @Test
  fun ellipticalRadiiOfAPercentage() {
    // `border-radius: 50%` of 100 × 60, as the engine sends it: 50/30 at every corner.
    val g = BoxGeometry(width = 100.0, height = 60.0, radii = List(4) { r(50.0, 30.0) })
    assertTrue(g.radii.all { it == r(50.0, 30.0) })
    assertFalse(g.isUniform)
  }

  @Test
  fun innerRadiiLoseTheAdjacentWidths() {
    val g = BoxGeometry(width = 100.0, height = 100.0, widths = listOf(1.0, 4.0, 8.0, 12.0), radii = List(4) { r(10.0) })
    assertEquals(listOf(r(0.0, 0.0), r(6.0, 9.0), r(6.0, 2.0), zero), g.innerRadii)
    assertEquals(Rect(12.0, 1.0, 84.0, 91.0), g.inner)
  }

  @Test
  fun uniformIsOneWidthAndOneCircularRadius() {
    assertTrue(BoxGeometry(width = 10.0, height = 10.0, widths = listOf(2.0, 2.0, 2.0, 2.0), radii = List(4) { r(3.0) }).isUniform)
    assertFalse(BoxGeometry(width = 10.0, height = 10.0, widths = listOf(2.0, 2.0, 2.0, 1.0)).isUniform)
  }

  @Test
  fun bordersWiderThanTheBoxMeet() {
    val g = BoxGeometry(width = 10.0, height = 10.0, widths = listOf(8.0, 8.0, 8.0, 8.0))
    assertTrue(g.inner.width == 0.0 && g.inner.height == 0.0)
  }
}
