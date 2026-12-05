// The interpolation of style values (StyleMix.kt) and of matrices (TransformMix.kt).

package com.margelo.nitro.css.motion

import com.margelo.nitro.css.paint.CssFilterOp
import com.margelo.nitro.css.paint.CssTransform3Op
import com.margelo.nitro.css.paint.Filter
import com.margelo.nitro.css.paint.Mat4
import com.margelo.nitro.css.paint.PathCommand
import com.margelo.nitro.css.paint.PathValue
import com.margelo.nitro.css.paint.SID
import com.margelo.nitro.css.paint.Shadow
import com.margelo.nitro.css.paint.StyleValue
import com.margelo.nitro.css.paint.Transform3Function
import com.margelo.nitro.css.paint.TransformFunction
import com.margelo.nitro.css.paint.TransformMath
import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Colors as they are: an `Rgba` is its ARGB, anything else no color. */
internal val plainColors = StyleMix.Colors { v -> (v as? StyleValue.Rgba)?.let { (it.a shl 24) or (it.r shl 16) or (it.g shl 8) or it.b } }

internal fun num(v: Float) = StyleValue.Number(v)

internal fun fn(op: CssTransform3Op, vararg args: Float) = Transform3Function(op, args.toList())

internal fun tf(vararg fns: Transform3Function) = StyleValue.Transform3(fns.toList())

internal fun translate(x: Float, y: Float = 0f, z: Float = 0f) = tf(fn(CssTransform3Op.TRANSLATE, x, y, z))

internal fun rotate(deg: Float) = tf(fn(CssTransform3Op.ROTATE, 0f, 0f, 1f, deg))

internal fun scale(x: Float, y: Float = x) = tf(fn(CssTransform3Op.SCALE, x, y, 1f))

/**
 * The same transform: a matrix and its multiple project a point to the same place, and a matrix that was
 * taken apart comes back with its last element 1, as CSS normalizes it.
 */
private fun assertMatrix(want: Mat4, got: Mat4, eps: Double = 1e-9, message: String = "") {
  val w = want.m[15]
  val g = got.m[15]
  for (i in 0 until 16) assertTrue(abs(want.m[i] / w - got.m[i] / g) <= eps, "$message element $i: ${got.m[i] / g}, wanted ${want.m[i] / w}")
}

private fun mix(style: Int, a: StyleValue, b: StyleValue, p: Double) = StyleMix.mix(style, a, b, p, plainColors)

class TransformMixTests {
  private val cases: List<Mat4> =
    listOf(
      Mat4(),
      Mat4.translate(10.0, -4.0, 2.0) * Mat4.rotate(0.0, 0.0, 1.0, 30.0) * Mat4.scale(2.0, 0.5, 1.0),
      Mat4.rotate(1.0, 1.0, 0.0, 50.0) * Mat4.scale(1.5, 1.5, 3.0),
      TransformMath.function(3, listOf(20f, 0f))!! * Mat4.rotate(0.0, 0.0, 1.0, -75.0),
      TransformMath.function(4, listOf(400f))!! * Mat4.rotate(0.0, 1.0, 0.0, 40.0) * Mat4.translate(5.0, 6.0, 7.0),
      // A flipped axis.
      Mat4.scale(-1.0, 1.0, 1.0) * Mat4.rotate(0.0, 0.0, 1.0, 20.0),
      Mat4.rotate(0.0, 0.0, 1.0, 180.0),
      Mat4.rotate(1.0, 0.0, 0.0, 179.0) * Mat4.rotate(0.0, 1.0, 0.0, 91.0),
    )

  @Test
  fun aMatrixTakenApartAndPutTogetherIsItself() {
    for ((i, m) in cases.withIndex()) {
      val parts = assertNotNull(TransformMix.decompose(m), "case $i")
      assertMatrix(m, TransformMix.recompose(parts), 1e-9, "case $i")
    }
  }

  @Test
  fun theEndsOfAMixAreTheMatrices() {
    for (a in cases) for (b in cases) {
      assertMatrix(a, TransformMix.mix(a, b, 0.0)!!, 1e-9)
      assertMatrix(b, TransformMix.mix(a, b, 1.0)!!, 1e-9)
    }
  }

  @Test
  fun eachFactorIsInterpolatedByItself() {
    assertMatrix(Mat4.rotate(0.0, 0.0, 1.0, 45.0), TransformMix.mix(Mat4(), Mat4.rotate(0.0, 0.0, 1.0, 90.0), 0.5)!!)
    assertMatrix(Mat4.translate(25.0, 10.0, 0.0), TransformMix.mix(Mat4(), Mat4.translate(100.0, 40.0, 0.0), 0.25)!!)
    assertMatrix(Mat4.scale(2.0, 2.0, 1.0), TransformMix.mix(Mat4(), Mat4.scale(3.0, 3.0, 1.0), 0.5)!!)
    // A rotation and a scale together, between other functions than the ends have.
    val a = Mat4.translate(10.0, 0.0, 0.0) * Mat4.scale(2.0, 2.0, 1.0)
    val b = Mat4.rotate(0.0, 0.0, 1.0, 60.0)
    val want = Mat4.translate(5.0, 0.0, 0.0) * Mat4.rotate(0.0, 0.0, 1.0, 30.0) * Mat4.scale(1.5, 1.5, 1.0)
    assertMatrix(want, TransformMix.mix(a, b, 0.5)!!)
  }

  @Test
  fun aRotationGoesTheShorterWay() {
    // 10° to 350° is 20° back through 0, not 340° forward.
    val got = TransformMix.mix(Mat4.rotate(0.0, 0.0, 1.0, 10.0), Mat4.rotate(0.0, 0.0, 1.0, 350.0), 0.5)!!
    assertMatrix(Mat4(), got)
  }

  @Test
  fun aMatrixWithoutAnInverseHasNoParts() {
    assertNull(TransformMix.decompose(Mat4.scale(0.0, 1.0, 1.0)))
    assertNull(TransformMix.mix(Mat4(), Mat4.scale(1.0, 0.0, 1.0), 0.5))
    assertNull(TransformMix.invert(Mat4.scale(0.0, 1.0, 1.0).m))
  }

  @Test
  fun theInverseTimesTheMatrixIsTheIdentity() {
    for (m in cases) assertMatrix(Mat4(), m * Mat4(TransformMix.invert(m.m)!!), 1e-9)
  }
}

class StyleMixTests {
  @Test
  fun numbers() {
    assertEquals(num(0.625f), mix(SID.OPACITY, num(1f), num(0.25f), 0.5))
    // A spring that overshoots: an opacity stays an opacity, an offset goes on.
    assertEquals(num(1f), mix(SID.OPACITY, num(0f), num(1f), 1.2))
    assertEquals(num(12f), mix(SID.OUTLINE_OFFSET, num(0f), num(10f), 1.2))
    assertEquals(num(0f), mix(SID.OUTLINE_WIDTH, num(4f), num(0f), 1.2))
    assertNull(mix(SID.OPACITY, num(1f), StyleValue.Keyword(1), 0.5))
  }

  @Test
  fun radii() {
    assertEquals(num(12f), mix(SID.BORDER_RADIUS.first, num(4f), num(20f), 0.5))
    assertEquals(StyleValue.Pair(12f, 7f), mix(SID.BORDER_RADIUS.first, num(4f), StyleValue.Pair(20f, 10f), 0.5))
    assertEquals(num(0f), mix(SID.BORDER_RADIUS.last, num(4f), num(0f), 1.5))
  }

  @Test
  fun colorsArePremultiplied() {
    val red = StyleValue.Rgba(255, 0, 0, 255)
    val clear = StyleValue.Rgba(0, 0, 0, 0)
    // A fade to transparent keeps the hue: half-way it is half-transparent red, not dark red.
    assertEquals(StyleValue.Rgba(255, 0, 0, 128), mix(SID.BACKGROUND_COLOR, red, clear, 0.5))
    // No color at all is a transparent one.
    assertEquals(StyleValue.Rgba(255, 0, 0, 64), mix(SID.BACKGROUND_COLOR, StyleValue.Null, red, 0.25))
    // Two colors of other alphas: the more opaque one weighs more.
    val got = mix(SID.BORDER_COLOR.first, StyleValue.Rgba(255, 0, 0, 128), StyleValue.Rgba(0, 0, 255, 255), 0.5) as StyleValue.Rgba
    assertEquals(192, got.a)
    assertEquals(85, got.r)
    assertEquals(170, got.b)
    assertEquals(StyleValue.Rgba(128, 0, 128, 255), mix(SID.COLOR, red, StyleValue.Rgba(0, 0, 255, 255), 0.5))
    assertEquals(0, StyleMix.mixArgb(null, null, 0.5))
  }

  @Test
  fun theIndividualTransformsInterpolateByTheirNumbers() {
    // A whole turn turns: half-way it is half a turn.
    assertEquals(rotate(180f), mix(SID.ROTATE, rotate(0f), rotate(360f), 0.5))
    assertEquals(translate(50f, -10f), mix(SID.TRANSLATE, StyleValue.Null, translate(100f, -20f), 0.5))
    assertEquals(scale(1.5f), mix(SID.SCALE, StyleValue.Null, scale(2f), 0.5))
    // A rotation from none takes the other's axis.
    val x = tf(fn(CssTransform3Op.ROTATE, 1f, 0f, 0f, 90f))
    assertEquals(tf(fn(CssTransform3Op.ROTATE, 1f, 0f, 0f, 45f)), mix(SID.ROTATE, StyleValue.Null, x, 0.5))
    // The value format's older transform (tag 7) mixes with the newer.
    val old = StyleValue.Transform(listOf(TransformFunction(TransformFunction.Kind.TRANSLATE, 10f, 0f)))
    assertEquals(translate(55f), mix(SID.TRANSFORM, old, translate(100f), 0.5))
  }

  @Test
  fun transformListsThatMatchInterpolateFunctionByFunction() {
    val a = tf(fn(CssTransform3Op.TRANSLATE, 0f, 0f, 0f), fn(CssTransform3Op.ROTATE, 0f, 0f, 1f, 0f))
    val b = tf(fn(CssTransform3Op.TRANSLATE, 100f, 0f, 0f), fn(CssTransform3Op.ROTATE, 0f, 0f, 1f, 720f))
    assertEquals(tf(fn(CssTransform3Op.TRANSLATE, 25f, 0f, 0f), fn(CssTransform3Op.ROTATE, 0f, 0f, 1f, 180f)), mix(SID.TRANSFORM, a, b, 0.25))
    // A shorter list is padded with identities: its missing rotation is a rotation by nothing.
    val short = tf(fn(CssTransform3Op.TRANSLATE, 20f, 0f, 0f))
    assertEquals(tf(fn(CssTransform3Op.TRANSLATE, 60f, 0f, 0f), fn(CssTransform3Op.ROTATE, 0f, 0f, 1f, 360f)), mix(SID.TRANSFORM, short, b, 0.5))
    assertEquals(tf(fn(CssTransform3Op.TRANSLATE, 60f, 0f, 0f), fn(CssTransform3Op.ROTATE, 0f, 0f, 1f, 360f)), mix(SID.TRANSFORM, b, short, 0.5))
    // perspective() by the reciprocal of its length: from none (infinite) to 100 is 200 half-way.
    val p = mix(SID.TRANSFORM, StyleValue.Null, tf(fn(CssTransform3Op.PERSPECTIVE, 100f)), 0.5)
    assertEquals(tf(fn(CssTransform3Op.PERSPECTIVE, 200f)), p)
  }

  @Test
  fun transformListsThatDoNotMatchGoThroughTheirMatrices() {
    val got = mix(SID.TRANSFORM, rotate(90f), scale(3f), 0.5) as StyleValue.Transform3
    assertEquals(1, got.functions.size)
    assertEquals(CssTransform3Op.MATRIX3D, got.functions[0].op)
    val m = TransformMath.matrix(got)
    val want = Mat4.rotate(0.0, 0.0, 1.0, 45.0) * Mat4.scale(2.0, 2.0, 1.0)
    for (i in 0 until 16) assertEquals(want.m[i], m.m[i], 1e-5, "element $i")
    // Rotations about other axes too.
    val turn = mix(SID.ROTATE, tf(fn(CssTransform3Op.ROTATE, 1f, 0f, 0f, 90f)), rotate(90f), 0.5) as StyleValue.Transform3
    assertEquals(CssTransform3Op.MATRIX3D, turn.functions[0].op)
    // A matrix that can't be taken apart: nothing between.
    assertNull(mix(SID.TRANSFORM, rotate(90f), tf(fn(CssTransform3Op.SCALE, 0f, 1f, 1f)), 0.5))
  }

  @Test
  fun originsInterpolateByCoordinate() {
    val a = StyleValue.Numbers(listOf(0f, 0f))
    val b = StyleValue.Numbers(listOf(100f, 50f, 10f))
    assertEquals(StyleValue.Numbers(listOf(50f, 25f, 5f)), mix(SID.TRANSFORM_ORIGIN, a, b, 0.5))
    assertNull(mix(SID.TRANSFORM_ORIGIN, StyleValue.Null, b, 0.5), "the host says where an origin that is not set is")
  }

  @Test
  fun shadows() {
    val black = StyleValue.Rgba(0, 0, 0, 255)
    val one = Shadow(0f, 8f, 16f, 2f, false, black)
    val two = Shadow(4f, 0f, 0f, 0f, false, StyleValue.Rgba(255, 0, 0, 255))
    // From none to two: each grows from nothing, transparent.
    val got = mix(SID.BOX_SHADOW, StyleValue.Null, StyleValue.Shadows(listOf(one, two)), 0.5)
    assertEquals(
      StyleValue.Shadows(
        listOf(Shadow(0f, 4f, 8f, 1f, false, StyleValue.Rgba(0, 0, 0, 128)), Shadow(2f, 0f, 0f, 0f, false, StyleValue.Rgba(255, 0, 0, 128))),
      ),
      got,
    )
    // Shadows that disagree on inset have nothing between them.
    val inset = one.copy(inset = true)
    assertNull(mix(SID.BOX_SHADOW, StyleValue.Shadows(listOf(one)), StyleValue.Shadows(listOf(inset)), 0.5))
    // A missing inset shadow is padded with an inset one.
    val padded = mix(SID.BOX_SHADOW, StyleValue.Shadows(emptyList()), StyleValue.Shadows(listOf(inset)), 0.5) as StyleValue.Shadows
    assertTrue(padded.shadows[0].inset)
  }

  @Test
  fun filters() {
    val dim = StyleValue.Filters(listOf(Filter.Amount(CssFilterOp.OPACITY, 0.4f)))
    assertEquals(StyleValue.Filters(listOf(Filter.Amount(CssFilterOp.OPACITY, 0.7f))), mix(SID.FILTER, StyleValue.Null, dim, 0.5))
    val shadow = StyleValue.Filters(listOf(Filter.Amount(CssFilterOp.OPACITY, 0.4f), Filter.DropShadow(0f, 6f, 10f, StyleValue.Rgba(0, 0, 0, 255))))
    assertEquals(
      StyleValue.Filters(listOf(Filter.Amount(CssFilterOp.OPACITY, 0.4f), Filter.DropShadow(0f, 3f, 5f, StyleValue.Rgba(0, 0, 0, 128)))),
      mix(SID.FILTER, dim, shadow, 0.5),
    )
    // blur() starts from no blur, brightness() from 1.
    val blur = StyleValue.Filters(listOf(Filter.Amount(CssFilterOp.BLUR, 8f), Filter.Amount(CssFilterOp.BRIGHTNESS, 2f)))
    assertEquals(
      StyleValue.Filters(listOf(Filter.Amount(CssFilterOp.BLUR, 4f), Filter.Amount(CssFilterOp.BRIGHTNESS, 1.5f))),
      mix(SID.FILTER, StyleValue.Filters(emptyList()), blur, 0.5),
    )
    assertNull(mix(SID.FILTER, dim, blur, 0.5), "other functions")
  }

  @Test
  fun paths() {
    fun square(s: Float) =
      StyleValue.Path(PathValue(false, listOf(PathCommand.Move(0f, 0f), PathCommand.Line(s, 0f), PathCommand.Line(s, s), PathCommand.Close)))
    assertEquals(square(15f), mix(SID.CLIP_PATH, square(10f), square(20f), 0.5))
    val triangle = StyleValue.Path(PathValue(false, listOf(PathCommand.Move(0f, 0f), PathCommand.Line(10f, 0f), PathCommand.Close)))
    assertNull(mix(SID.CLIP_PATH, square(10f), triangle, 0.5))
    assertNull(mix(SID.CLIP_PATH, StyleValue.Null, square(10f), 0.5))
  }

  @Test
  fun aStyleThatHasNothingBetweenItsValues() {
    assertNull(mix(SID.MIX_BLEND_MODE, StyleValue.Keyword(0), StyleValue.Keyword(3), 0.5))
    assertNull(mix(SID.FONT_SIZE, num(14f), num(22f), 0.5), "the engine steps text metrics itself")
  }

  @Test
  fun componentsAreTheEngines() {
    assertEquals(listOf(0.5), StyleMix.components(SID.OPACITY, num(0.5f))!!.toList())
    assertEquals(listOf(0.0, 0.0, 0.0), StyleMix.components(SID.TRANSLATE, StyleValue.Null)!!.toList())
    assertEquals(listOf(1.0, 1.0, 1.0), StyleMix.components(SID.SCALE, tf())!!.toList())
    assertEquals(listOf(10.0, -4.0, 0.0), StyleMix.components(SID.TRANSLATE, translate(10f, -4f))!!.toList())
    assertEquals(listOf(-90.0), StyleMix.components(SID.ROTATE, tf(fn(CssTransform3Op.ROTATE, 0f, 0f, -1f, 90f)))!!.toList())
    assertNull(StyleMix.components(SID.ROTATE, tf(fn(CssTransform3Op.ROTATE, 1f, 0f, 0f, 90f))))
    assertNull(StyleMix.components(SID.BACKGROUND_COLOR, StyleValue.Rgba(0, 0, 0, 255)))
    assertEquals(translate(1f, 2f, 3f), StyleMix.fromComponents(SID.TRANSLATE, doubleArrayOf(1.0, 2.0, 3.0)))
    assertEquals(rotate(45f), StyleMix.fromComponents(SID.ROTATE, doubleArrayOf(45.0)))
    assertEquals(num(1f), StyleMix.fromComponents(SID.OPACITY, doubleArrayOf(1.3)))
  }
}
