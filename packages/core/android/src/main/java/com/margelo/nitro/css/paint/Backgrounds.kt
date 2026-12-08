// The Kotlin side of ios/Paint/Backgrounds.swift: the platform-independent part — the gradient ramp, each gradient tile as the
// parameters of an Android shader, the boxes a layer clips to, where a layer's tiles go. The layers
// themselves are drawn on a Canvas by the Android painter (BoxDrawable.kt).
//
// Changes from the Swift:
// - A tile is a plan for Android's shaders (`LinearGradient`, `RadialGradient` with a local matrix
//   for an ellipse, `SweepGradient` rotated to CSS's `from` angle) where the Swift makes a
//   `CAGradientLayer` (`axial`, `radial`, `conic`). A repeating linear or radial gradient is one
//   period's shader in `TileMode.REPEAT`, a repeating conic one wedges (`Wedges`): on the GPU a shader
//   of many stops is drawn from a color table, which loses a period that is thin against them all. Skia's gradients interpolate gamma-encoded sRGB
//   with straight alpha, as Core Animation does, so the Swift's densification applies unchanged:
//   between two stops whose interpolation the shader doesn't draw (another space, another alpha, a
//   color out of sRGB) `GradientRamp.SEGMENTS` steps of CSS's interpolation are inserted.
// - Colors are ARGB ints in sRGB (Android's `Color` ints): a color out of sRGB is gamut-mapped into it
//   (CSS Color 4 §13.2, `ColorMath.gamutMap`), where iOS draws it in display-p3.
// - Dropped: the luminance of a mask's stops (`mask-image` isn't drawn on Android, BoxStyle.kt
//   reports it), image layers (not drawn on iOS either) and
//   `background-clip: text` (not drawn on iOS either), blend names (the Android painter maps
//   `CssBlendMode` to `BlendMode` itself).

package com.margelo.nitro.css.paint

import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * Where this platform-independent part reports CSS it draws otherwise than asked: the painter's report (CssPaint.kt sets
 * it), nothing in the JVM tests.
 */
internal object PaintReport {
  var sink: (String) -> Unit = {}
}

/** The colors of a gradient's stops and the CSS interpolation between them. */
internal object GradientRamp {
  class Stop(val position: Double, val color: ColorInSpace)

  /** Transparent black: a stop whose color isn't known (an unknown role). */
  val TRANSPARENT = ColorInSpace(ColorSpaceCode.SRGB, ColorChannels(0.0, 0.0, 0.0, alpha = 0.0))

  /** Steps inserted between two stops whose interpolation the shader doesn't draw. */
  const val SEGMENTS = 16

  /**
   * The color a share `t` of the way from `a` to `b`, in `space` by `hue`, premultiplied (CSS Color
   * 4 §12, CSS Images 4 §3.4).
   */
  fun mix(a: ColorInSpace, b: ColorInSpace, t: Double, space: ColorSpaceCode, hue: HueMethod): ColorInSpace =
    ColorInSpace(space, ColorMath.mix(space, hue, a, b, t, 1.0))

  /** The gradient's color at `p` on its line: the first stop's before it, the last one's after. */
  fun colorAt(p: Double, stops: List<Stop>, space: ColorSpaceCode, hue: HueMethod): ColorInSpace {
    val first = stops.firstOrNull() ?: return TRANSPARENT
    val last = stops.last()
    if (p <= first.position) return first.color
    if (p >= last.position) return last.color
    for (k in 1 until stops.size) {
      if (p <= stops[k].position) {
        val a = stops[k - 1]
        val b = stops[k]
        val span = b.position - a.position
        return if (span > 0) mix(a.color, b.color, (p - a.position) / span, space, hue) else b.color
      }
    }
    return last.color
  }

  /**
   * The stops of a repeating gradient over `lo…hi` of its line: its stops again every period (the
   * distance from the first to the last), as far as the range goes.
   */
  fun repeated(stops: List<Stop>, lo: Double, hi: Double, limit: Int = 4_096): List<Stop> {
    val first = stops.firstOrNull() ?: return stops
    val last = stops.last()
    val period = last.position - first.position
    if (!(period > 1e-9)) return stops
    val k0 = floor((lo - first.position) / period).toInt()
    val k1 = ceil((hi - first.position) / period).toInt()
    val count = max(k1 - k0, 1)
    if (count.toLong() * stops.size > limit) {
      PaintReport.sink("a repeating gradient of $count periods over its box is drawn with one period: more than $limit stops")
      return stops
    }
    val out = ArrayList<Stop>(count * stops.size)
    for (k in k0 until k0 + count) {
      for (s in stops) out.add(Stop(s.position + k * period, s.color))
    }
    return out
  }

  /** The stops cut to `lo…hi`: a stop at each end that falls inside them with the color there. */
  fun clipped(stops: List<Stop>, lo: Double, hi: Double, space: ColorSpaceCode, hue: HueMethod): List<Stop> {
    if (stops.isEmpty()) return stops
    val out = ArrayList(stops.filter { it.position in lo..hi })
    if (stops.first().position < lo) out.add(0, Stop(lo, colorAt(lo, stops, space, hue)))
    if (stops.last().position > hi) out.add(Stop(hi, colorAt(hi, stops, space, hue)))
    return out
  }

  /**
   * The stops with each run at one position cut to its first and last: CSS's gradient is the
   * first's color up to the position and the last's after it (CSS Images 3 §3.5.3), and the ones
   * between show nowhere.
   */
  fun edges(stops: List<Stop>): List<Stop> {
    val out = ArrayList<Stop>(stops.size)
    for ((k, s) in stops.withIndex()) {
      val samePrev = k > 0 && kotlin.math.abs(stops[k - 1].position - s.position) <= 1e-9
      val sameNext = k + 1 < stops.size && kotlin.math.abs(stops[k + 1].position - s.position) <= 1e-9
      if (samePrev && sameNext) continue
      out.add(s)
    }
    return out
  }

  private fun inGamut(c: DoubleArray): Boolean = c.all { it >= -1e-4 && it <= 1 + 1e-4 }

  /**
   * Whether the shader's own interpolation between two stops is CSS's: sRGB, the same alpha
   * (premultiplied is then straight), both in sRGB's gamut.
   */
  fun linear(a: ColorInSpace, b: ColorInSpace, space: ColorSpaceCode): Boolean {
    if (space != ColorSpaceCode.SRGB) return false
    val ca = ColorMath.convert(a.channels, a.space, ColorSpaceCode.SRGB)
    val cb = ColorMath.convert(b.channels, b.space, ColorSpaceCode.SRGB)
    return kotlin.math.abs(ca.alphaValue - cb.alphaValue) < 1e-6 && inGamut(ca.values) && inGamut(cb.values)
  }

  /** The ramp a shader draws: positions on the gradient line and their ARGB colors. */
  class Ramp(val positions: DoubleArray, val colors: IntArray) {
    val size: Int get() = colors.size
  }

  private fun isPolar(space: ColorSpaceCode): Boolean =
    space == ColorSpaceCode.OKLCH || space == ColorSpaceCode.LCH || space == ColorSpaceCode.HSL || space == ColorSpaceCode.HWB

  /**
   * Whether CSS interpolation between `a` and `b` in `space` by `hue` is constant: identical colors in `space`
   * (except a polar `longer hue` interpolation, which sweeps the whole hue circle even when both ends match).
   */
  private fun constant(a: ColorInSpace, b: ColorInSpace, space: ColorSpaceCode, hue: HueMethod): Boolean {
    if (hue == HueMethod.LONGER && isPolar(space)) return false
    val ca = ColorMath.convert(a.channels, a.space, space)
    val cb = ColorMath.convert(b.channels, b.space, space)
    if (kotlin.math.abs(ca.alphaValue - cb.alphaValue) > 1e-6) return false
    if (ca.alphaValue <= 1e-6) return true
    val va = ca.values
    val vb = cb.values
    return kotlin.math.abs(va[0] - vb[0]) <= 1e-6 &&
      kotlin.math.abs(va[1] - vb[1]) <= 1e-6 &&
      kotlin.math.abs(va[2] - vb[2]) <= 1e-6
  }

  /** The stops the shader draws: each stop, and between two whose interpolation it doesn't draw, `SEGMENTS` steps of CSS's. */
  fun densified(stops: List<Stop>, space: ColorSpaceCode, hue: HueMethod): Ramp {
    val first = stops.firstOrNull() ?: return Ramp(DoubleArray(0), IntArray(0))
    val positions = ArrayList<Double>()
    val colors = ArrayList<Int>()
    positions.add(first.position)
    colors.add(argb(mix(first.color, first.color, 0.0, space, hue)))
    for (k in 1 until max(stops.size, 1)) {
      val a = stops[k - 1]
      val b = stops[k]
      val span = b.position - a.position
      if (span > 1e-9 && !constant(a.color, b.color, space, hue) && !linear(a.color, b.color, space)) {
        for (i in 1 until SEGMENTS) {
          val t = i.toDouble() / SEGMENTS
          positions.add(a.position + span * t)
          colors.add(argb(mix(a.color, b.color, t, space, hue)))
        }
      }
      positions.add(b.position)
      colors.add(argb(mix(b.color, b.color, 0.0, space, hue)))
    }
    return Ramp(positions.toDoubleArray(), colors.toIntArray())
  }

  /**
   * A color as an Android color int: sRGB; a color out of sRGB gamut-mapped into it (the Swift maps
   * into display-p3, which Core Animation draws).
   */
  fun argb(c: ColorInSpace): Int {
    val alpha = min(max(c.channels.alphaValue, 0.0), 1.0)
    val srgb = ColorMath.convert(c.channels, c.space, ColorSpaceCode.SRGB).values
    val rgb = if (inGamut(srgb)) srgb else ColorMath.gamutMap(ColorMath.toXYZ(c.space, c.channels.values), ColorSpaceCode.SRGB)
    fun u8(v: Double) = (min(max(v, 0.0), 1.0) * 255).roundToInt()
    return (u8(alpha) shl 24) or (u8(rgb[0]) shl 16) or (u8(rgb[1]) shl 8) or u8(rgb[2])
  }

  /**
   * A mask's stop by its luminance (CSS Masking 1 §7.3: 0.2125 R + 0.7154 G + 0.0721 B of sRGB, times alpha), as the
   * alpha of black. Between stops the alpha interpolates linearly; the Swift takes the luminance of each densified
   * point of the interpolated color, which differs a little for stops of different hues.
   */
  fun luminance(stop: Stop): Stop {
    val c = stop.color
    val alpha = min(max(c.channels.alphaValue, 0.0), 1.0)
    val v = ColorMath.convert(c.channels, c.space, ColorSpaceCode.SRGB).values.map { min(max(it, 0.0), 1.0) }
    val l = (0.2125 * v[0] + 0.7154 * v[1] + 0.0721 * v[2]) * alpha
    return Stop(stop.position, ColorInSpace(ColorSpaceCode.SRGB, ColorChannels(0.0, 0.0, 0.0, alpha = l)))
  }

  /** The average of the stops' colors, premultiplied in sRGB: a repeating gradient of no length. */
  fun average(stops: List<Stop>): ColorInSpace {
    if (stops.isEmpty()) return TRANSPARENT
    val sum = DoubleArray(4)
    for (s in stops) {
      val c = ColorMath.convert(s.color.channels, s.color.space, ColorSpaceCode.SRGB)
      val a = c.alphaValue
      val v = c.values
      for (i in 0 until 3) sum[i] += v[i] * a
      sum[3] += a
    }
    val n = stops.size.toDouble()
    val a = sum[3] / n
    return ColorInSpace(
      ColorSpaceCode.SRGB,
      ColorChannels(
        if (a > 0) sum[0] / n / a else 0.0, if (a > 0) sum[1] / n / a else 0.0, if (a > 0) sum[2] / n / a else 0.0, alpha = a,
      ),
    )
  }
}

/**
 * One gradient tile as an Android shader takes it (`GradientTile.make` of the Swift), in the tile's
 * own coordinates (dp, origin at the tile's top-left); positions 0…1.
 */
internal sealed class GradientPlan {
  /** Draws nothing (no stops; an image layer). */
  data object Empty : GradientPlan()

  /** One color over the tile (a degenerate gradient). */
  data class Solid(val color: Int) : GradientPlan()

  /** `LinearGradient` from `(x0, y0)` to `(x1, y1)`, clamped, or repeated (`repeat`: the ramp is one period). */
  class Linear(
    val x0: Double, val y0: Double, val x1: Double, val y1: Double, val colors: IntArray, val positions: FloatArray,
    val repeat: Boolean = false,
  ) : GradientPlan()

  /**
   * `RadialGradient` at `(cx, cy)` of radius `rx`, scaled by `ry / rx` vertically about its center; clamped, or
   * repeated (`repeat`: the ramp is one period, from the center out).
   */
  class Radial(
    val cx: Double, val cy: Double, val rx: Double, val ry: Double, val colors: IntArray, val positions: FloatArray,
    val repeat: Boolean = false,
  ) : GradientPlan()

  /**
   * `SweepGradient` at `(cx, cy)` starting `fromDegrees` clockwise from up (CSS's `from`); Android's
   * starts at 3 o'clock, so the painter rotates it by `fromDegrees − 90`.
   */
  class Conic(val cx: Double, val cy: Double, val fromDegrees: Double, val colors: IntArray, val positions: FloatArray) :
    GradientPlan()

  /**
   * A repeating conic gradient around `(cx, cy)` from `fromDegrees` clockwise from up (`SweepGradient` has no tile
   * mode): carries [period] for single-pass AGSL / tile-cached rendering and lazily builds the full-turn [ramp] for
   * wedge rasterization when needed (API < 33, software canvas, or periods exceeding [MAX_AGSL_STOPS]).
   */
  class Wedges private constructor(
    val cx: Double,
    val cy: Double,
    val fromDegrees: Double,
    val period: ConicPeriod?,
    rampProvider: () -> GradientRamp.Ramp,
  ) : GradientPlan() {
    constructor(cx: Double, cy: Double, fromDegrees: Double, ramp: GradientRamp.Ramp, period: ConicPeriod? = null) :
      this(cx, cy, fromDegrees, period, { ramp })

    val ramp: GradientRamp.Ramp by lazy(LazyThreadSafetyMode.NONE, rampProvider)

    companion object {
      internal fun lazy(cx: Double, cy: Double, fromDegrees: Double, period: ConicPeriod?, rampProvider: () -> GradientRamp.Ramp): Wedges =
        Wedges(cx, cy, fromDegrees, period, rampProvider)
    }
    /** One color over `from…to` of the turn (shares of it, 0…1). */
    data class Run(val from: Double, val to: Double, val color: Int)

    /**
     * The runs the painter fills, in order around the turn: one run per stretch of one color, and a color change in
     * steps of half a degree at most (the colors between as the shader interpolates them: straight sRGB). Ramp
     * segments and steps that come out the same color side by side are one run: a ramp densified for a color space
     * has `GradientRamp.SEGMENTS` segments where its two stops are one color.
     */
    fun runs(): List<Run> {
      val r = ramp
      val out = ArrayList<Run>()
      fun add(from: Double, to: Double, color: Int) {
        val last = out.lastOrNull()
        if (last != null && last.color == color) out[out.size - 1] = Run(last.from, to, color) else out.add(Run(from, to, color))
      }
      if (r.size == 1) add(0.0, 1.0, r.colors[0])
      for (k in 1 until r.size) {
        val a = r.positions[k - 1]
        val span = r.positions[k] - a
        if (!(span > 1e-12)) continue
        val ca = r.colors[k - 1]
        val cz = r.colors[k]
        if (ca == cz) {
          add(a, a + span, ca)
          continue
        }
        val steps = max(ceil(span * 720).toInt(), 1)
        for (i in 0 until steps) {
          val t = (i + 0.5) / steps
          add(a + span * i / steps, a + span * (i + 1) / steps, mixArgb(ca, cz, t))
        }
      }
      return out
    }

    /** The color a share `t` of the way from `a` to `b`, by channel of straight ARGB. */
    private fun mixArgb(a: Int, b: Int, t: Double): Int {
      var out = 0
      for (shift in intArrayOf(24, 16, 8, 0)) {
        val ca = (a ushr shift) and 0xFF
        val cb = (b ushr shift) and 0xFF
        out = out or ((ca + (cb - ca) * t).roundToInt().coerceIn(0, 255) shl shift)
      }
      return out
    }
  }

  companion object {
    /** The plan of `layer`'s gradient for a tile `w` × `h`, its stops resolved (`stops`). */
    fun make(layer: Layer, stops0: List<GradientRamp.Stop>, w0: Double, h0: Double): GradientPlan {
      val space = ColorSpaceCode.fromWire(layer.space)
      val hue = HueMethod.fromWire(layer.hue)
      var stops = stops0
      val w = max(w0, 1e-6)
      val h = max(h0, 1e-6)
      if (stops.isEmpty()) return Empty
      if (layer.repeating && stops.last().position - stops.first().position <= 1e-9) return Solid(GradientRamp.argb(GradientRamp.average(stops)))
      val corners = listOf(0.0 to 0.0, w to 0.0, w to h, 0.0 to h)
      fun solidLast() = Solid(GradientRamp.argb(stops.last().color))
      return when (val image = layer.image) {
        is LayerImage.Linear -> {
          val x1 = image.x1.toDouble()
          val y1 = image.y1.toDouble()
          val x2 = image.x2.toDouble()
          val y2 = image.y2.toDouble()
          val dx = x2 - x1
          val dy = y2 - y1
          val len2 = dx * dx + dy * dy
          if (!(len2 > 1e-12)) return solidLast()
          if (layer.repeating) {
            // One period along the line, from the first stop, repeated by the shader both ways.
            val first = stops.first().position
            val last = stops.last().position
            val ramp = ramp(stops, first, last, space, hue) ?: return solidLast()
            return Linear(x1 + dx * first, y1 + dy * first, x1 + dx * last, y1 + dy * last, ramp.first, ramp.second, repeat = true)
          }
          var lo = stops.first().position
          var hi = stops.last().position
          if (hi - lo <= 1e-9) {
            // Every stop at one point (`brand 50%, canvas 50%`): the first color before it, the last
            // after it, a hard edge between (CSS Images 3 §3.5.3) — over the line's own length, so
            // the edge stays where it is.
            lo = min(lo, 0.0)
            hi = max(hi, lo + 1)
          }
          val ramp = ramp(stops, lo, hi, space, hue) ?: return solidLast()
          Linear(x1 + dx * lo, y1 + dy * lo, x1 + dx * hi, y1 + dy * hi, ramp.first, ramp.second)
        }
        is LayerImage.Radial -> {
          val cx = image.cx.toDouble()
          val cy = image.cy.toDouble()
          val rx = image.rx.toDouble()
          val ry = image.ry.toDouble()
          if (!(rx > 1e-9 && ry > 1e-9)) return solidLast()
          if (layer.repeating) {
            // One period from the center out (the stops again over 0…period, cut there), repeated by the shader.
            val period = stops.last().position - stops.first().position
            val one = GradientRamp.clipped(GradientRamp.repeated(stops, 0.0, period), 0.0, period, space, hue)
            val ramp = ramp(one, 0.0, period, space, hue) ?: return solidLast()
            return Radial(cx, cy, rx * period, ry * period, ramp.first, ramp.second, repeat = true)
          }
          stops = GradientRamp.clipped(stops, 0.0, Double.MAX_VALUE, space, hue)
          val hi = stops.last().position
          if (!(hi > 1e-9)) return solidLast()
          val ramp = ramp(stops, 0.0, hi, space, hue) ?: return solidLast()
          Radial(cx, cy, rx * hi, ry * hi, ramp.first, ramp.second)
        }
        is LayerImage.Conic -> {
          if (layer.repeating) {
            val origStops = stops
            val first = origStops.first().position
            val last = origStops.last().position
            val periodLen = last - first
            val periodRamp = GradientRamp.densified(GradientRamp.edges(origStops), space, hue)
            if (periodRamp.size == 0) return solidLast()
            val conicPeriod = if (periodLen > 1e-9 && periodRamp.size >= 2) {
              val normPos = FloatArray(periodRamp.size) { ((periodRamp.positions[it] - first) / periodLen).toFloat().coerceIn(0f, 1f) }
              ConicPeriod(first, periodLen, normPos, periodRamp.colors, periodAverageArgb(normPos, periodRamp.colors))
            } else {
              null
            }
            return Wedges.lazy(image.cx.toDouble(), image.cy.toDouble(), image.from.toDouble(), conicPeriod) {
              val rep = GradientRamp.clipped(GradientRamp.repeated(origStops, 0.0, 1.0), 0.0, 1.0, space, hue)
              GradientRamp.densified(GradientRamp.edges(rep), space, hue)
            }
          }
          stops = GradientRamp.clipped(stops, 0.0, 1.0, space, hue)
          val ramp = ramp(stops, 0.0, 1.0, space, hue) ?: return solidLast()
          Conic(image.cx.toDouble(), image.cy.toDouble(), image.from.toDouble(), ramp.first, ramp.second)
        }
        is LayerImage.Image -> Empty
      }
    }

    /** Span-weighted premultiplied sRGB average over a normalized `[0, 1]` period ramp. */
    private fun periodAverageArgb(positions: FloatArray, colors: IntArray): Int {
      if (colors.isEmpty()) return 0
      var sr = 0.0
      var sg = 0.0
      var sb = 0.0
      var sa = 0.0
      var total = 0.0
      for (i in 1 until colors.size) {
        val span = (positions[i] - positions[i - 1]).toDouble()
        if (span <= 1e-9) continue
        val c0 = colors[i - 1]
        val c1 = colors[i]
        val a0 = ((c0 ushr 24) and 0xFF) / 255.0
        val a1 = ((c1 ushr 24) and 0xFF) / 255.0
        sr += ((((c0 shr 16) and 0xFF) / 255.0) * a0 + (((c1 shr 16) and 0xFF) / 255.0) * a1) * 0.5 * span
        sg += ((((c0 shr 8) and 0xFF) / 255.0) * a0 + (((c1 shr 8) and 0xFF) / 255.0) * a1) * 0.5 * span
        sb += (((c0 and 0xFF) / 255.0) * a0 + ((c1 and 0xFF) / 255.0) * a1) * 0.5 * span
        sa += (a0 + a1) * 0.5 * span
        total += span
      }
      if (total <= 1e-9) return colors[0]
      val a = (sa / total).coerceIn(0.0, 1.0)
      fun u8(v: Double) = (v.coerceIn(0.0, 1.0) * 255.0).roundToInt()
      if (a <= 1e-6) return 0
      return (u8(a) shl 24) or (u8(sr / total / a) shl 16) or (u8(sg / total / a) shl 8) or u8(sb / total / a)
    }

    /**
     * The shader's colors and positions over `lo…hi`; `null` for fewer than two (a shader needs two:
     * the tile is then one color).
     */
    private fun ramp(
      stops: List<GradientRamp.Stop>, lo: Double, hi: Double, space: ColorSpaceCode, hue: HueMethod,
    ): Pair<IntArray, FloatArray>? {
      val r = GradientRamp.densified(GradientRamp.edges(stops), space, hue)
      if (r.size < 2) return null
      val positions = FloatArray(r.size) { ((r.positions[it] - lo) / (hi - lo)).toFloat() }
      return r.colors to positions
    }
  }
}

/**
 * The boxes a layer clips to (CSS Backgrounds 3 §3.7): the border box, the padding box and the
 * content box, each along its corners.
 */
internal class LayerBoxes(
  val geometry: BoxGeometry,
  /** The used padding, top, right, bottom, left (only a view that draws its own content knows it). */
  val padding: List<Double>,
  val continuous: Boolean,
) {
  /** The box of a `CssLayerClip` code (`text` and an unknown one: the border box). */
  fun box(clip: Int): Pair<Rect, List<CornerRadius>> {
    val g = geometry
    return when (CssLayerClip.fromCode(clip)) {
      CssLayerClip.PADDING_BOX -> g.inner to g.innerRadii
      CssLayerClip.CONTENT_BOX -> {
        val d = listOf(g.widths[0] + padding[0], g.widths[1] + padding[1], g.widths[2] + padding[2], g.widths[3] + padding[3])
        val (origin, inner) = BorderPieces.inset(g, d, List(4) { 0.0 })
        Rect(origin.x, origin.y, inner.width, inner.height) to inner.radii
      }
      else -> Rect(0.0, 0.0, g.width, g.height) to g.radii
    }
  }

  fun path(clip: Int): BoxPath {
    val (r, radii) = box(clip)
    return BoxPaths.rect(r.x, r.y, r.width, r.height, radii, continuous)
  }

  /** The box of a `CssLayerClip` code as the shape a layer is clipped to. */
  fun shape(clip: Int): BoxShape {
    val (r, radii) = box(clip)
    return BoxPaths.shape(r.x, r.y, r.width, r.height, radii, continuous)
  }
}

/** Where a layer's tiles go along one axis: the first instance's index and how many. */
internal data class TileRun(val first: Int, val count: Int) {
  companion object {
    /** The number of tile instances one layer may draw. */
    const val TILE_LIMIT = 10_000

    /**
     * The instances of a tile at `origin`, `size` long, `spacing` apart, that cover `lo…hi`: the
     * first where the tiles start to cover the range; one when the axis doesn't repeat.
     */
    fun instances(origin: Double, size: Double, spacing: Double, lo: Double, hi: Double, repeats: Boolean): TileRun {
      val step = size + max(spacing, 0.0)
      if (!repeats || !(step > 0)) return TileRun(0, 1)
      val first = floor((lo - origin - size) / step).toInt() + 1
      val last = ceil((hi - origin) / step).toInt() - 1
      return TileRun(first, max(last - first + 1, 1))
    }

    /** Both axes, kept within [TILE_LIMIT] instances; `true` in `second` when the limit cut them. */
    fun both(x: TileRun, y: TileRun): Pair<Pair<TileRun, TileRun>, Boolean> {
      if (x.count.toLong() * y.count <= TILE_LIMIT) return (x to y) to false
      val cx = min(x.count, TILE_LIMIT)
      val cy = max(min(y.count, TILE_LIMIT / cx), 1)
      return (TileRun(x.first, cx) to TileRun(y.first, cy)) to true
    }
  }
}
