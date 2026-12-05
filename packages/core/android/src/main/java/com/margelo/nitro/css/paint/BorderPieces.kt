// The Kotlin side of ios/Paint/BorderStyles.swift: the platform-independent part. Unlike the Swift:
// a piece is the path for one geometry (the
// Swift keeps a closure of the geometry for radius transitions; no animations here) and its color
// is an ARGB int resolved for the view's scheme (the Swift's dynamic `UIColor`); the shading of the
// 3D styles works on that int. The shape layers (`BorderPainting`, `OutlinePainter`) become Canvas
// drawing in the Android painter (BoxDrawable.kt, OutlineDrawable.kt).
//
// Border and outline styles as CSS draws them (CSS Backgrounds 3 §4.3, CSS UI 4 §4):
// `dashed` and `dotted` stroke a side's centerline with a pattern fitted to its length, dashes and
// dots at both ends as Chromium draws them; `double` fills two bands of a third of the width;
// `groove`, `ridge`, `inset` and `outset` fill the side (or its two halves) with the darker and
// lighter shades of the color, as Chromium and WebKit shade them. A side keeps the joins of
// `BoxPaths.sides`: neighbouring sides meet along the corner diagonals.
//
// An outline is a border of its own geometry: the border box grown by `outline-offset` plus its
// width, the corners' radii grown with it (a square corner stays square), drawn by the same pieces
// outside the border edge.

package com.margelo.nitro.css.paint

import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/** How a piece is drawn. */
internal sealed class PiecePaint {
  /** Filled even-odd. */
  data object Fill : PiecePaint()

  /** A centerline stroked `width` wide with a dash pattern (`on`, `off`); `round` caps draw dots. */
  data class Stroke(val width: Double, val dash: DoubleArray, val round: Boolean) : PiecePaint() {
    override fun equals(other: Any?): Boolean =
      other is Stroke && width == other.width && dash.contentEquals(other.dash) && round == other.round

    override fun hashCode(): Int = (width.hashCode() * 31 + dash.contentHashCode()) * 31 + round.hashCode()
  }
}

/** One drawn piece of a border or an outline: its path (dp), how it is drawn, its ARGB color. */
internal class BorderPiece(val path: BoxPath, val paint: PiecePaint, val color: Int)

internal object BorderPieces {
  /**
   * Whether a `LineStyle` code is drawn as a solid ring by the painter's color groups (`null` and an
   * unknown code are `solid`; `none` and `hidden` never come with a width).
   */
  fun isSolid(style: Int): Boolean =
    when (CssLineStyle.fromCode(style)) {
      CssLineStyle.DASHED, CssLineStyle.DOTTED, CssLineStyle.DOUBLE, CssLineStyle.GROOVE, CssLineStyle.RIDGE,
      CssLineStyle.INSET, CssLineStyle.OUTSET -> false
      else -> true
    }

  /**
   * The whole border of `g` as `BoxPainter.paint` groups it: the sides in a solid style one piece per
   * color (the whole ring when all four share it), in side order of their first side; then the
   * pieces of the sides in other styles.
   */
  fun border(g: BoxGeometry, styles: IntArray, colors: IntArray, continuous: Boolean): List<BorderPiece> {
    val groups = ArrayList<Pair<Int, MutableList<BoxGeometry.Side>>>()
    val styled = ArrayList<BoxGeometry.Side>()
    for (side in BoxGeometry.Side.entries) {
      if (!(g.widths[side.ordinal] > 0)) continue
      if (!isSolid(styles[side.ordinal])) {
        styled.add(side)
        continue
      }
      val c = colors[side.ordinal]
      val k = groups.indexOfFirst { it.first == c }
      if (k >= 0) groups[k].second.add(side) else groups.add(c to mutableListOf(side))
    }
    val out = ArrayList<BorderPiece>()
    for ((color, sides) in groups) {
      val path = if (sides.size == 4) BoxPaths.ring(g, continuous) else BoxPaths.sides(g, sides, continuous)
      out.add(BorderPiece(path, PiecePaint.Fill, color))
    }
    out.addAll(pieces(g, styles, colors, styled, continuous))
    return out
  }

  /**
   * The pieces of the sides `sides` of `g`, each in its style and color. `offset` moves every path
   * (an outline's geometry starts outside the border box).
   */
  fun pieces(
    g: BoxGeometry,
    styles: IntArray,
    colors: IntArray,
    sides: List<BoxGeometry.Side>,
    continuous: Boolean,
    offset: PathPoint = PathPoint.ZERO,
  ): List<BorderPiece> {
    val out = ArrayList<BorderPiece>()
    fun moved(p: BoxPath) = p.translated(offset.x, offset.y)
    for (side in sides) {
      val w = g.widths[side.ordinal]
      if (!(w > 0)) continue
      val color = colors[side.ordinal]
      val style = styles[side.ordinal]
      when (CssLineStyle.fromCode(style)) {
        CssLineStyle.DASHED, CssLineStyle.DOTTED -> {
          val dotted = style == CssLineStyle.DOTTED.code
          val line = centerline(g, side, continuous)
          val length = line.length()
          val pattern = if (dotted) dotPattern(length, w) else dashPattern(length, w)
          if (pattern == null) {
            // Too short for a pattern: the side is solid, as browsers draw it.
            out.add(BorderPiece(moved(BoxPaths.sides(g, listOf(side), continuous)), PiecePaint.Fill, color))
          } else {
            out.add(BorderPiece(moved(line), PiecePaint.Stroke(w, pattern, dotted), color))
          }
        }
        CssLineStyle.DOUBLE -> {
          if (w >= 3) {
            // Two lines of a third of the width each, the space between them the third left.
            val third = g.widths.map { it / 3 }
            out.add(BorderPiece(moved(band(g, List(4) { 0.0 }, third, side, continuous)), PiecePaint.Fill, color))
            out.add(BorderPiece(moved(band(g, g.widths.map { 2 * it / 3 }, third, side, continuous)), PiecePaint.Fill, color))
          } else {
            // Browsers draw a `double` below 3 pt solid.
            out.add(BorderPiece(moved(BoxPaths.sides(g, listOf(side), continuous)), PiecePaint.Fill, color))
          }
        }
        CssLineStyle.GROOVE, CssLineStyle.RIDGE -> {
          // Two halves, shaded as `inset` then `outset` (`groove`), or the other way round.
          val groove = style == CssLineStyle.GROOVE.code
          val half = g.widths.map { it / 2 }
          out.add(
            BorderPiece(moved(band(g, List(4) { 0.0 }, half, side, continuous)), PiecePaint.Fill, Shading.color(color, side, groove)),
          )
          out.add(BorderPiece(moved(band(g, half, half, side, continuous)), PiecePaint.Fill, Shading.color(color, side, !groove)))
        }
        CssLineStyle.INSET, CssLineStyle.OUTSET -> {
          val inset = style == CssLineStyle.INSET.code
          out.add(BorderPiece(moved(BoxPaths.sides(g, listOf(side), continuous)), PiecePaint.Fill, Shading.color(color, side, inset)))
        }
        else ->
          // `solid`, an unknown code.
          out.add(BorderPiece(moved(BoxPaths.sides(g, listOf(side), continuous)), PiecePaint.Fill, color))
      }
    }
    return out
  }

  // Bands and centerlines

  /**
   * The box `g` inset by `d` per side (top, right, bottom, left): its rectangle's origin and its
   * geometry, the radii less the inset (CSS's inner radii), with border widths `w`.
   */
  fun inset(g: BoxGeometry, d: List<Double>, w: List<Double>): Pair<PathPoint, BoxGeometry> {
    val radii = listOf(
      CornerRadius(g.radii[0].x - d[3], g.radii[0].y - d[0]),
      CornerRadius(g.radii[1].x - d[1], g.radii[1].y - d[0]),
      CornerRadius(g.radii[2].x - d[1], g.radii[2].y - d[2]),
      CornerRadius(g.radii[3].x - d[3], g.radii[3].y - d[2]),
    ).mapIndexed { k, r -> if (g.radii[k].isZero || r.isZero) CornerRadius.ZERO else r }
    val inner = BoxGeometry(g.width - d[1] - d[3], g.height - d[0] - d[2], w, radii)
    return PathPoint(d[3], d[0]) to inner
  }

  /**
   * The part of side `side` between the box inset by `from` and that inset grown by `width` inward:
   * one band of a `double`, `groove` or `ridge` border.
   */
  fun band(g: BoxGeometry, from: List<Double>, width: List<Double>, side: BoxGeometry.Side, continuous: Boolean): BoxPath {
    val (origin, inner) = inset(g, from, width)
    return BoxPaths.sides(inner, listOf(side), continuous).translated(origin.x, origin.y)
  }

  /**
   * The line halfway through side `side`, from the join with the side before it to the join with
   * the side after it, along the corners' curves halfway between the outer and the inner edge,
   * clockwise.
   */
  fun centerline(g: BoxGeometry, side: BoxGeometry.Side, continuous: Boolean): BoxPath {
    val p = BoxPath()
    if (!(g.width > 0 && g.height > 0)) return p
    val half = g.widths.map { it / 2 }
    val (origin, mid) = inset(g, half, half)
    val corners = BoxPaths.corners(origin.x, origin.y, mid.width, mid.height, mid.radii, continuous)
    val o = BoxPaths.outerPoints(g)
    val n = BoxPaths.innerPoints(g)
    val s = side.ordinal
    val k = (s + 1) % 4
    val a = corners[s].split(BoxPaths.crossing(corners[s], o[s], n[s])).second
    val b = corners[k].split(BoxPaths.crossing(corners[k], o[k], n[k])).first
    p.moveTo(a.start)
    p.add(a)
    p.lineTo(b.start)
    p.add(b)
    return p
  }

  // Patterns

  /**
   * `dashed`: dashes three widths long with gaps as long, the gaps stretched or shrunk so the side
   * starts and ends with a dash (Chromium); `null` when fewer than two dashes fit.
   */
  fun dashPattern(length: Double, width: Double): DoubleArray? {
    val dash = 3 * max(width, 1.0)
    val n = swiftRound((length + dash) / (2 * dash))
    if (n < 2) return null
    val gap = (length - n * dash) / (n - 1)
    if (!(gap > 0)) return null
    return doubleArrayOf(dash, gap)
  }

  /**
   * `dotted`: round dots as wide as the side, about one width apart, a dot at each end: zero dashes
   * with round caps; `null` when fewer than two dots fit.
   */
  fun dotPattern(length: Double, width: Double): DoubleArray? {
    val w = max(width, 1.0)
    val n = swiftRound(length / (2 * w))
    if (n < 1 || !(length > 0)) return null
    return doubleArrayOf(0.0, length / n)
  }

  /** Swift's `rounded()` (half away from zero) as an `Int`. */
  private fun swiftRound(v: Double): Int = if (v >= 0) Math.floor(v + 0.5).toInt() else -Math.floor(-v + 0.5).toInt()
}

/**
 * The shades of the 3D border styles (Chromium's `CalculateBorderStyleColor`): `inset` darkens the
 * top and left sides and lightens the bottom and right ones, `outset` the other way round; `groove`
 * is an `inset` outer half and an `outset` inner one, `ridge` the reverse. A color that is already
 * darker than the dark base isn't darkened, one lighter than the light base isn't lightened. On
 * ARGB ints resolved for the scheme (the Swift's is a dynamic color; here the box is resolved again
 * on a scheme change).
 */
internal object Shading {
  fun color(argb: Int, side: BoxGeometry.Side, inset: Boolean): Int {
    val darken = (side == BoxGeometry.Side.TOP || side == BoxGeometry.Side.LEFT) == inset
    val c = components(argb)
    return argbOf(if (darken) dark(c) else light(c))
  }

  /** r, g, b, a in 0…1. */
  fun components(argb: Int): DoubleArray =
    doubleArrayOf(
      ((argb shr 16) and 0xFF) / 255.0, ((argb shr 8) and 0xFF) / 255.0, (argb and 0xFF) / 255.0,
      ((argb ushr 24) and 0xFF) / 255.0,
    )

  fun argbOf(c: DoubleArray): Int {
    fun u8(v: Double) = (min(max(v, 0.0), 1.0) * 255).roundToInt()
    return (u8(c[3]) shl 24) or (u8(c[0]) shl 16) or (u8(c[1]) shl 8) or u8(c[2])
  }

  private fun distance2(c: DoubleArray, to: Double): Double {
    val d0 = c[0] - to
    val d1 = c[1] - to
    val d2 = c[2] - to
    return d0 * d0 + d1 * d1 + d2 * d2
  }

  /** Darker: each channel times `(v − ⅓) / v`, `v` the largest; black becomes 0x545454. */
  fun dark(c: DoubleArray): DoubleArray {
    val baseDark = 0x20 / 255.0
    if (!(distance2(c, 0.0) > 3 * baseDark * baseDark)) return c
    val v = maxOf(c[0], c[1], c[2])
    if (!(v > 0)) return doubleArrayOf(0x54 / 255.0, 0x54 / 255.0, 0x54 / 255.0, c[3])
    val m = max(0.0, (v - 0.33) / v)
    return doubleArrayOf(c[0] * m, c[1] * m, c[2] * m, c[3])
  }

  /** Lighter: each channel times `min(1, v + ⅓) / v`; black becomes 0x545454. */
  fun light(c: DoubleArray): DoubleArray {
    val baseLight = 0xeb / 255.0
    if (!(distance2(c, 1.0) > 3 * (1 - baseLight) * (1 - baseLight))) return c
    val v = maxOf(c[0], c[1], c[2])
    if (!(v > 0)) return doubleArrayOf(0x54 / 255.0, 0x54 / 255.0, 0x54 / 255.0, c[3])
    val m = min(1.0, v + 0.33) / v
    return doubleArrayOf(min(c[0] * m, 1.0), min(c[1] * m, 1.0), min(c[2] * m, 1.0), c[3])
  }
}

/** `outline-*` (styles 93–96): the geometry and the pieces, as `OutlinePainter.update`. */
internal object OutlinePieces {
  /** The geometry of an outline `width` wide at `offset` outside the box `g`, and its origin. */
  fun geometry(g: BoxGeometry, width: Double, offset: Double): Pair<PathPoint, BoxGeometry>? {
    val grow = offset + width
    val w = g.width + 2 * grow
    val h = g.height + 2 * grow
    if (!(w > 0 && h > 0 && width > 0)) return null
    val radii = g.radii.map { if (it.isZero) CornerRadius.ZERO else CornerRadius(it.x + grow, it.y + grow) }
    return PathPoint(-grow, -grow) to BoxGeometry(w, h, List(4) { width }, radii)
  }

  /**
   * The pieces of an outline in style `style` (`auto`, the platform's focus ring, is a solid ring:
   * Android draws no ring for a plain view either), in the box's coordinates.
   */
  fun pieces(g: BoxGeometry, width: Double, offset: Double, style: Int, color: Int, continuous: Boolean): List<BorderPiece> {
    val (origin, og) = geometry(g, width, offset) ?: return emptyList()
    val side = if (style == CssLineStyle.AUTO.code) CssLineStyle.SOLID.code else style
    if (BorderPieces.isSolid(side)) {
      return listOf(BorderPiece(BoxPaths.ring(og, continuous).translated(origin.x, origin.y), PiecePaint.Fill, color))
    }
    return BorderPieces.pieces(og, IntArray(4) { side }, IntArray(4) { color }, BoxGeometry.Side.entries, continuous, origin)
  }
}
