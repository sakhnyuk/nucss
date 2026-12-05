// A style value between two style values: what a view shows part of the way through a transition
// or between two key frames. The engine sends the values (css-paint's `StyleValue`, the ones a
// paint batch carries) and decides what animates and when; this is the interpolation of CSS
// Transitions 1 §"Animation of property types" / CSS Values 4 §3 for the visual styles a host
// plays, with nothing of a platform in it:
//
// - numbers and lengths linearly (an `opacity` stays within 0 … 1);
// - a corner's radius by its two lengths;
// - colors in sRGB with premultiplied alpha (CSS Color 4 §12.3 for legacy colors), so a fade to or
//   from transparent keeps the other end's hue;
// - `translate`, `rotate`, `scale` and the functions of matching `transform` lists argument by
//   argument (a whole turn turns; `perspective()` by the reciprocal of its length), a shorter list
//   padded with identity functions, lists that don't match through their matrices (TransformMix);
// - `box-shadow` and `filter` lists entry by entry, the shorter padded (transparent shadows, the
//   functions' initial values);
// - a `clip-path` between paths of the same commands, point by point.
//
// `null`: nothing between the two (keywords, shadows that disagree on `inset`, other shapes): the
// caller switches at the middle, as CSS's discrete animation does.
//
// The iOS host interpolates layer values, because Core Animation does; its `Interpolation` and
// `StyleLerp` (ios/Motion) are the nearest counterparts. Platform-independent.

package com.margelo.nitro.css.motion

import com.margelo.nitro.css.paint.CssFilterOp
import com.margelo.nitro.css.paint.CssTransform3Op
import com.margelo.nitro.css.paint.Filter
import com.margelo.nitro.css.paint.PathCommand
import com.margelo.nitro.css.paint.PathValue
import com.margelo.nitro.css.paint.SID
import com.margelo.nitro.css.paint.Shadow
import com.margelo.nitro.css.paint.StyleValue
import com.margelo.nitro.css.paint.Transform3Function
import com.margelo.nitro.css.paint.TransformFunction
import com.margelo.nitro.css.paint.TransformMath
import kotlin.math.roundToInt
import kotlin.math.sqrt

internal object StyleMix {
  /** A color value as ARGB for the view it is for (its scheme); `null`: no color. */
  fun interface Colors {
    fun argb(value: StyleValue): Int?
  }

  private val colorStyles = setOf(SID.COLOR, SID.BACKGROUND_COLOR, SID.OUTLINE_COLOR, SID.TEXT_DECORATION_COLOR)
  private val transformStyles = setOf(SID.TRANSFORM, SID.TRANSLATE, SID.ROTATE, SID.SCALE)

  fun isColor(style: Int) = style in colorStyles || style in SID.BORDER_COLOR

  fun isTransform(style: Int) = style in transformStyles

  /** The value `p` of the way from `a` to `b` (`p` may leave 0 … 1: a spring, a cubic that overshoots). */
  fun mix(style: Int, a: StyleValue, b: StyleValue, p: Double, colors: Colors): StyleValue? =
    when {
      style == SID.OPACITY -> number(a, b, p)?.let { StyleValue.Number(it.coerceIn(0f, 1f)) }
      style == SID.OUTLINE_WIDTH || style in SID.BORDER_WIDTH -> number(a, b, p)?.let { StyleValue.Number(maxOf(it, 0f)) }
      style == SID.OUTLINE_OFFSET || style == SID.PERSPECTIVE -> number(a, b, p)?.let { StyleValue.Number(it) }
      style in SID.BORDER_RADIUS -> radius(a, b, p)
      isColor(style) -> color(colors.argb(a), colors.argb(b), p)
      isTransform(style) -> transform(a, b, p)
      style == SID.TRANSFORM_ORIGIN || style == SID.PERSPECTIVE_ORIGIN -> numbers(a, b, p)
      style == SID.BOX_SHADOW -> shadows(a, b, p, colors)
      style == SID.FILTER -> filters(a, b, p, colors)
      style == SID.CLIP_PATH -> path(a, b, p)
      else -> null
    }

  private fun lerp(a: Float, b: Float, p: Double): Float = (a + (b - a) * p).toFloat()

  private fun number(a: StyleValue, b: StyleValue, p: Double): Float? {
    if (a !is StyleValue.Number || b !is StyleValue.Number) return null
    return lerp(a.value, b.value, p)
  }

  private fun pair(v: StyleValue): FloatArray? =
    when (v) {
      is StyleValue.Number -> floatArrayOf(v.value, v.value)
      is StyleValue.Pair -> floatArrayOf(v.first, v.second)
      else -> null
    }

  private fun radius(a: StyleValue, b: StyleValue, p: Double): StyleValue? {
    val x = pair(a) ?: return null
    val y = pair(b) ?: return null
    val h = maxOf(lerp(x[0], y[0], p), 0f)
    val v = maxOf(lerp(x[1], y[1], p), 0f)
    return if (h == v) StyleValue.Number(h) else StyleValue.Pair(h, v)
  }

  private fun numbers(a: StyleValue, b: StyleValue, p: Double): StyleValue? {
    if (a !is StyleValue.Numbers || b !is StyleValue.Numbers) return null
    val n = maxOf(a.values.size, b.values.size)
    return StyleValue.Numbers(List(n) { lerp(a.values.getOrElse(it) { 0f }, b.values.getOrElse(it) { 0f }, p) })
  }

  // Colors

  /** Between two ARGB colors, premultiplied, in sRGB; no color is a transparent one. */
  fun mixArgb(a: Int?, b: Int?, p: Double): Int {
    val x = a ?: 0
    val y = b ?: 0
    val ax = (x ushr 24) / 255.0
    val ay = (y ushr 24) / 255.0
    val alpha = (ax + (ay - ax) * p).coerceIn(0.0, 1.0)
    if (alpha <= 0.0) return 0
    fun channel(shift: Int): Int {
      val cx = ((x ushr shift) and 0xFF) * ax
      val cy = ((y ushr shift) and 0xFF) * ay
      return ((cx + (cy - cx) * p) / alpha).roundToInt().coerceIn(0, 255)
    }
    return ((alpha * 255).roundToInt() shl 24) or (channel(16) shl 16) or (channel(8) shl 8) or channel(0)
  }

  private fun rgba(argb: Int) = StyleValue.Rgba((argb ushr 16) and 0xFF, (argb ushr 8) and 0xFF, argb and 0xFF, argb ushr 24)

  private fun color(a: Int?, b: Int?, p: Double): StyleValue = rgba(mixArgb(a, b, p))

  // Transforms

  /** A transform value's functions; `null` for a value that is none. */
  fun functions(v: StyleValue): List<Transform3Function>? =
    when (v) {
      StyleValue.Null -> emptyList()
      is StyleValue.Transform3 -> v.functions
      is StyleValue.Transform ->
        v.functions.map { f ->
          when (f.kind) {
            TransformFunction.Kind.TRANSLATE -> Transform3Function(CssTransform3Op.TRANSLATE, listOf(f.a, f.b, 0f))
            TransformFunction.Kind.SCALE -> Transform3Function(CssTransform3Op.SCALE, listOf(f.a, f.b, 1f))
            TransformFunction.Kind.ROTATE -> Transform3Function(CssTransform3Op.ROTATE, listOf(0f, 0f, 1f, f.a))
          }
        }
      else -> null
    }

  /** The function of `f`'s kind that changes nothing. */
  private fun identity(f: Transform3Function): Transform3Function =
    when (f.op) {
      CssTransform3Op.SCALE -> Transform3Function(f.op, listOf(1f, 1f, 1f))
      CssTransform3Op.ROTATE -> Transform3Function(f.op, f.args.take(3) + 0f)
      CssTransform3Op.PERSPECTIVE -> Transform3Function(f.op, listOf(0f))
      CssTransform3Op.MATRIX -> Transform3Function(f.op, listOf(1f, 0f, 0f, 1f, 0f, 0f))
      CssTransform3Op.MATRIX3D -> Transform3Function(f.op, List(16) { if (it % 5 == 0) 1f else 0f })
      else -> Transform3Function(f.op, f.args.map { 0f })
    }

  private fun transform(a: StyleValue, b: StyleValue, p: Double): StyleValue? {
    var fa = functions(a) ?: return null
    var fb = functions(b) ?: return null
    // The shorter list is padded with the identities of the longer's functions.
    if (fa.size < fb.size && matches(fa, fb.subList(0, fa.size))) fa = fa + fb.subList(fa.size, fb.size).map(::identity)
    if (fb.size < fa.size && matches(fb, fa.subList(0, fb.size))) fb = fb + fa.subList(fb.size, fa.size).map(::identity)
    if (fa.size == fb.size && matches(fa, fb)) {
      return StyleValue.Transform3(fa.indices.map { function(fa[it], fb[it], p) })
    }
    // Lists of other functions: through their matrices.
    val m = TransformMix.mix(TransformMath.matrix(StyleValue.Transform3(fa)), TransformMath.matrix(StyleValue.Transform3(fb)), p) ?: return null
    return StyleValue.Transform3(listOf(Transform3Function(CssTransform3Op.MATRIX3D, TransformMath.matrix3dArgs(m))))
  }

  private fun matches(a: List<Transform3Function>, b: List<Transform3Function>): Boolean =
    a.size == b.size && a.indices.all { a[it].op == b[it].op && a[it].args.size == b[it].args.size }

  private fun function(a: Transform3Function, b: Transform3Function, p: Double): Transform3Function =
    when (a.op) {
      CssTransform3Op.ROTATE -> rotation(a, b, p)
      // CSS interpolates a perspective by the reciprocal of its length; none is an infinite one.
      CssTransform3Op.PERSPECTIVE -> {
        fun reciprocal(d: Float) = if (d > 0f) 1.0 / d else 0.0
        val r = reciprocal(a.args[0]) + (reciprocal(b.args[0]) - reciprocal(a.args[0])) * p
        Transform3Function(a.op, listOf(if (r > 0) (1.0 / r).toFloat() else 0f))
      }
      CssTransform3Op.MATRIX, CssTransform3Op.MATRIX3D -> matrices(a, b, p)
      else -> Transform3Function(a.op, a.args.indices.map { lerp(a.args[it], b.args[it], p) })
    }

  /** Two rotations: about one axis by the angle; about two axes through their matrices. */
  private fun rotation(a: Transform3Function, b: Transform3Function, p: Double): Transform3Function {
    fun axis(f: Transform3Function): FloatArray? {
      val len = sqrt(f.args[0] * f.args[0] + f.args[1] * f.args[1] + f.args[2] * f.args[2])
      return if (len == 0f) null else floatArrayOf(f.args[0] / len, f.args[1] / len, f.args[2] / len)
    }
    val xa = axis(a)
    val xb = axis(b)
    // A rotation by nothing has any axis: the other's.
    val one = when {
      xa == null || a.args[3] == 0f -> xb ?: xa
      xb == null || b.args[3] == 0f -> xa
      (0 until 3).all { kotlin.math.abs(xa[it] - xb[it]) < 1e-6f } -> xa
      else -> null
    }
    if (one == null && xa != null && xb != null) return matrices(a, b, p)
    val x = one ?: floatArrayOf(0f, 0f, 1f)
    return Transform3Function(a.op, listOf(x[0], x[1], x[2], lerp(a.args[3], b.args[3], p)))
  }

  private fun matrices(a: Transform3Function, b: Transform3Function, p: Double): Transform3Function {
    val ma = TransformMath.function(a.op.code, a.args)
    val mb = TransformMath.function(b.op.code, b.args)
    val m = if (ma != null && mb != null) TransformMix.mix(ma, mb, p) else null
    return if (m != null) Transform3Function(CssTransform3Op.MATRIX3D, TransformMath.matrix3dArgs(m)) else if (p < 0.5) a else b
  }

  // Shadows and filters

  private fun shadows(a: StyleValue, b: StyleValue, p: Double, colors: Colors): StyleValue? {
    val x = when (a) { is StyleValue.Shadows -> a.shadows; StyleValue.Null -> emptyList(); else -> return null }
    val y = when (b) { is StyleValue.Shadows -> b.shadows; StyleValue.Null -> emptyList(); else -> return null }
    val n = maxOf(x.size, y.size)
    val out = ArrayList<Shadow>(n)
    for (i in 0 until n) {
      val s = x.getOrNull(i)
      val t = y.getOrNull(i)
      // A missing shadow is the other at no offset, no blur and no spread, transparent.
      val from = s ?: Shadow(0f, 0f, 0f, 0f, t!!.inset, StyleValue.Rgba(0, 0, 0, 0))
      val to = t ?: Shadow(0f, 0f, 0f, 0f, s!!.inset, StyleValue.Rgba(0, 0, 0, 0))
      if (from.inset != to.inset) return null
      out.add(
        Shadow(
          lerp(from.x, to.x, p), lerp(from.y, to.y, p), maxOf(lerp(from.blur, to.blur, p), 0f), lerp(from.spread, to.spread, p),
          from.inset, color(colors.argb(from.color), colors.argb(to.color), p),
        ),
      )
    }
    return StyleValue.Shadows(out)
  }

  /** The filter of `f`'s kind that changes nothing (Filter Effects 1 §12); `null` when it has none here. */
  private fun identity(f: Filter): Filter? =
    when (f) {
      is Filter.Amount ->
        when (f.op) {
          CssFilterOp.BRIGHTNESS, CssFilterOp.CONTRAST, CssFilterOp.OPACITY, CssFilterOp.SATURATE -> Filter.Amount(f.op, 1f)
          else -> Filter.Amount(f.op, 0f)
        }
      is Filter.DropShadow -> Filter.DropShadow(0f, 0f, 0f, StyleValue.Rgba(0, 0, 0, 0))
      is Filter.Material -> null
    }

  private fun filters(a: StyleValue, b: StyleValue, p: Double, colors: Colors): StyleValue? {
    val x = when (a) { is StyleValue.Filters -> a.filters; StyleValue.Null -> emptyList(); else -> return null }
    val y = when (b) { is StyleValue.Filters -> b.filters; StyleValue.Null -> emptyList(); else -> return null }
    val n = maxOf(x.size, y.size)
    val out = ArrayList<Filter>(n)
    for (i in 0 until n) {
      val from = x.getOrNull(i) ?: identity(y[i]) ?: return null
      val to = y.getOrNull(i) ?: identity(x[i]) ?: return null
      out.add(
        when {
          from is Filter.Amount && to is Filter.Amount && from.op == to.op -> Filter.Amount(from.op, lerp(from.value, to.value, p))
          from is Filter.DropShadow && to is Filter.DropShadow ->
            Filter.DropShadow(
              lerp(from.x, to.x, p), lerp(from.y, to.y, p), maxOf(lerp(from.blur, to.blur, p), 0f),
              color(colors.argb(from.color), colors.argb(to.color), p),
            )
          else -> return null
        },
      )
    }
    return StyleValue.Filters(out)
  }

  // Paths

  private fun path(a: StyleValue, b: StyleValue, p: Double): StyleValue? {
    if (a !is StyleValue.Path || b !is StyleValue.Path) return null
    val x = a.path
    val y = b.path
    if (x.evenOdd != y.evenOdd || x.commands.size != y.commands.size || x.commands.isEmpty()) return null
    val out = ArrayList<PathCommand>(x.commands.size)
    for (i in x.commands.indices) {
      val s = x.commands[i]
      val t = y.commands[i]
      out.add(
        when {
          s is PathCommand.Move && t is PathCommand.Move -> PathCommand.Move(lerp(s.x, t.x, p), lerp(s.y, t.y, p))
          s is PathCommand.Line && t is PathCommand.Line -> PathCommand.Line(lerp(s.x, t.x, p), lerp(s.y, t.y, p))
          s is PathCommand.Cubic && t is PathCommand.Cubic ->
            PathCommand.Cubic(
              lerp(s.x1, t.x1, p), lerp(s.y1, t.y1, p), lerp(s.x2, t.x2, p), lerp(s.y2, t.y2, p), lerp(s.x, t.x, p), lerp(s.y, t.y, p),
            )
          s is PathCommand.Close && t is PathCommand.Close -> PathCommand.Close
          else -> return null
        },
      )
    }
    return StyleValue.Path(PathValue(x.evenOdd, out))
  }

  // Components, for a spring that keeps each one's speed

  /**
   * The components of a number-valued style, as the engine counts them when it hands over start
   * velocities (crates/css-motion/src/interp.rs `components`): `opacity` one number, `translate`
   * x, y, z, `scale` x, y, z, `rotate` an angle in degrees about z. `null` for anything else.
   */
  fun components(style: Int, v: StyleValue): DoubleArray? {
    if (style == SID.OPACITY) return (v as? StyleValue.Number)?.let { doubleArrayOf(it.value.toDouble()) }
    val fns = functions(v) ?: return null
    if (fns.size > 1) return null
    val f = fns.firstOrNull()
    return when (style) {
      SID.TRANSLATE ->
        if (f == null) DoubleArray(3) else if (f.op == CssTransform3Op.TRANSLATE) DoubleArray(3) { f.args[it].toDouble() } else null
      SID.SCALE ->
        if (f == null) DoubleArray(3) { 1.0 } else if (f.op == CssTransform3Op.SCALE) DoubleArray(3) { f.args[it].toDouble() } else null
      SID.ROTATE ->
        when {
          f == null -> doubleArrayOf(0.0)
          f.op == CssTransform3Op.ROTATE && f.args[0] == 0f && f.args[1] == 0f && f.args[2] != 0f ->
            doubleArrayOf(f.args[3].toDouble() * if (f.args[2] < 0f) -1.0 else 1.0)
          else -> null
        }
      else -> null
    }
  }

  /** The value of `style` with these components: the inverse of [components]. */
  fun fromComponents(style: Int, c: DoubleArray): StyleValue? {
    fun one(op: CssTransform3Op, args: List<Float>) = StyleValue.Transform3(listOf(Transform3Function(op, args)))
    return when {
      style == SID.OPACITY && c.size == 1 -> StyleValue.Number(c[0].toFloat().coerceIn(0f, 1f))
      style == SID.TRANSLATE && c.size == 3 -> one(CssTransform3Op.TRANSLATE, c.map { it.toFloat() })
      style == SID.SCALE && c.size == 3 -> one(CssTransform3Op.SCALE, c.map { it.toFloat() })
      style == SID.ROTATE && c.size == 1 -> one(CssTransform3Op.ROTATE, listOf(0f, 0f, 1f, c[0].toFloat()))
      else -> null
    }
  }
}
