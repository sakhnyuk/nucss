package com.nucss.paint

import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class TransformMathTests {

  private fun referenceMatrix9(
    translate: StyleValue,
    rotate: StyleValue,
    scale: StyleValue,
    transform: StyleValue,
    origin: List<Float>,
    widthDp: Float,
    heightDp: Float,
    density: Float,
  ): FloatArray? {
    if (translate == StyleValue.Null && rotate == StyleValue.Null &&
      scale == StyleValue.Null && transform == StyleValue.Null
    ) {
      return null
    }
    val m = listOf(translate, rotate, scale, transform).map(TransformMath::matrix).reduce { a, b -> a * b }
    val ox = (origin.getOrNull(0) ?: (widthDp / 2f)).toDouble()
    val oy = (origin.getOrNull(1) ?: (heightDp / 2f)).toDouble()
    val oz = (origin.getOrNull(2) ?: 0f).toDouble()
    val d = density.toDouble()
    val px =
      Mat4.scale(d, d, 1.0) * Mat4.translate(ox, oy, oz) * m * Mat4.translate(-ox, -oy, -oz) *
        Mat4.scale(1.0 / d, 1.0 / d, 1.0)
    if (px.isIdentity) return null
    val v = px.m
    return intArrayOf(0, 1, 3, 4, 5, 7, 12, 13, 15).map { v[it].toFloat() }.toFloatArray()
  }

  private fun assertMatrixClose(expected: FloatArray, actual: FloatArray, eps: Float = 1e-4f) {
    assertEquals(9, expected.size)
    assertEquals(9, actual.size)
    for (i in 0 until 9) {
      assertTrue(
        abs(expected[i] - actual[i]) <= eps,
        "index $i: expected ${expected[i]}, got ${actual[i]}",
      )
    }
  }

  private fun fn3(op: CssTransform3Op, vararg args: Float) =
    Transform3Function(op, args.toList())

  @Test
  fun composeViewMatrix9MatchesReferenceForIdentityAnd2DTransforms() {
    val scratch = TransformMath.Scratch()

    // Identity
    assertFalse(
      TransformMath.composeViewMatrix9(
        StyleValue.Null, StyleValue.Null, StyleValue.Null, StyleValue.Null,
        emptyList(), 200f, 100f, 2.8125f, scratch,
      ),
    )

    // Rotating arm with uniform scale + nested rotate: pure 2D without skew.
    val rotate = StyleValue.Transform3(listOf(fn3(CssTransform3Op.ROTATE, 0f, 0f, 1f, 37.5f)))
    val translate = StyleValue.Transform3(listOf(fn3(CssTransform3Op.TRANSLATE, 12.5f, -8.0f, 0f)))
    val uniformScale = StyleValue.Transform3(listOf(fn3(CssTransform3Op.SCALE, 1.25f, 1.25f, 1f)))
    val transform = StyleValue.Transform3(
      listOf(
        fn3(CssTransform3Op.TRANSLATE, 4f, 6f, 0f),
        fn3(CssTransform3Op.ROTATE, 0f, 0f, 1f, -15f),
      ),
    )
    val origin = listOf(10f, 80f, 0f)
    val ref = referenceMatrix9(translate, rotate, uniformScale, transform, origin, 200f, 100f, 2.8125f)!!
    assertTrue(
      TransformMath.composeViewMatrix9(
        translate, rotate, uniformScale, transform, origin, 200f, 100f, 2.8125f, scratch,
      ),
    )
    assertMatrixClose(ref, scratch.mat9)

    // Pure 2D transform decomposes cleanly without skew/perspective.
    assertTrue(TransformMath.decompose2D(scratch.mat9, scratch.parts))
    assertTrue(abs(scratch.parts[2] - 22.5f) < 1e-2f, "expected net rotation ~22.5 deg, got ${scratch.parts[2]}")
    assertTrue(abs(scratch.parts[3] - 1.25f) < 1e-3f)
    assertTrue(abs(scratch.parts[4] - 1.25f) < 1e-3f)

    // Non-uniform scale followed by rotation introduces shear: matrix still matches reference, decompose2D rejects it.
    val anisoScale = StyleValue.Transform3(listOf(fn3(CssTransform3Op.SCALE, 1.25f, 0.75f, 1f)))
    val refSkew = referenceMatrix9(translate, rotate, anisoScale, transform, origin, 200f, 100f, 2.8125f)!!
    assertTrue(
      TransformMath.composeViewMatrix9(
        translate, rotate, anisoScale, transform, origin, 200f, 100f, 2.8125f, scratch,
      ),
    )
    assertMatrixClose(refSkew, scratch.mat9)
    assertFalse(TransformMath.decompose2D(scratch.mat9, scratch.parts))
  }

  @Test
  fun composeViewMatrix9MatchesReferenceForPerspectiveAnd3DOrigin() {
    val scratch = TransformMath.Scratch()
    // Perspective tilt: perspective(700px) rotateX(9deg) scale(0.98)
    val tilt = StyleValue.Transform3(
      listOf(
        fn3(CssTransform3Op.PERSPECTIVE, 700f),
        fn3(CssTransform3Op.ROTATE, 1f, 0f, 0f, 9f),
        fn3(CssTransform3Op.SCALE, 0.98f, 0.98f, 1f),
      ),
    )
    val origin = listOf(180f, 110f, 20f)
    val ref = referenceMatrix9(
      StyleValue.Null, StyleValue.Null, StyleValue.Null, tilt,
      origin, 360f, 220f, 2.8125f,
    )!!
    assertTrue(
      TransformMath.composeViewMatrix9(
        StyleValue.Null, StyleValue.Null, StyleValue.Null, tilt,
        origin, 360f, 220f, 2.8125f, scratch,
      ),
    )
    assertMatrixClose(ref, scratch.mat9)

    // Perspective transform cannot be represented as 2D View properties.
    assertFalse(TransformMath.decompose2D(scratch.mat9, scratch.parts))
  }

  @Test
  fun decompose2DRejectsSkewAndHandlesCollapsedXAxis() {
    val scratch = TransformMath.Scratch()
    val skew = StyleValue.Transform3(listOf(fn3(CssTransform3Op.SKEW, 12f, 0f)))
    assertTrue(
      TransformMath.composeViewMatrix9(
        StyleValue.Null, StyleValue.Null, StyleValue.Null, skew,
        emptyList(), 100f, 100f, 2.0f, scratch,
      ),
    )
    assertFalse(TransformMath.decompose2D(scratch.mat9, scratch.parts))

    // Collapsed scaleX(0) with scaleY(1.5) still decomposes cleanly.
    val collapsed = StyleValue.Transform3(listOf(fn3(CssTransform3Op.SCALE, 0f, 1.5f, 1f)))
    assertTrue(
      TransformMath.composeViewMatrix9(
        StyleValue.Null, StyleValue.Null, StyleValue.Null, collapsed,
        listOf(0f, 0f, 0f), 100f, 100f, 2.0f, scratch,
      ),
    )
    assertTrue(TransformMath.decompose2D(scratch.mat9, scratch.parts))
    assertTrue(abs(scratch.parts[3]) < 1e-5f)
    assertTrue(abs(scratch.parts[4] - 1.5f) < 1e-5f)
  }

  @Test
  fun effectiveOriginResetsToCenterWhenShownOriginIsNull() {
    val baseOrigin = listOf(10f, 20f, 0f)
    // Absent from shown -> keeps baseOrigin.
    assertEquals(baseOrigin, TransformMath.effectiveOrigin(baseOrigin, emptyMap()))
    // Present as Numbers -> uses shown origin.
    val shownNums = listOf(50f, 60f, 0f)
    assertEquals(
      shownNums,
      TransformMath.effectiveOrigin(baseOrigin, mapOf(SID.TRANSFORM_ORIGIN to StyleValue.Numbers(shownNums))),
    )
    // Present as non-Numbers (e.g. StyleValue.Null) -> resets to emptyList() (center), not baseOrigin.
    assertEquals(
      emptyList(),
      TransformMath.effectiveOrigin(baseOrigin, mapOf(SID.TRANSFORM_ORIGIN to StyleValue.Null)),
    )
  }
}
