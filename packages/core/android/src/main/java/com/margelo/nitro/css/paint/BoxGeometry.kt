// The Kotlin side of ios/Paint/BoxGeometry.swift.
//
// The geometry of a CSS box's border and corners (CSS Backgrounds 3 §5 "Rounded Corners",
// §4 "Borders"), for hosts that draw borders per side and radii per corner themselves.
// Platform-independent; points, origin at the top-left corner of the border box. Numbers are
// `Double`, as in the Swift; `min` / `max` are Swift's (`swiftMin`, `swiftMax`) and equality is
// IEEE's, as Swift's `==` of `Double`.

package com.margelo.nitro.css.paint

/** Swift's `min(x, y)`: `y < x ? y : x`. */
private fun swiftMin(x: Double, y: Double): Double = if (y < x) y else x

/** Swift's `max(x, y)`: `y >= x ? y : x`. */
private fun swiftMax(x: Double, y: Double): Double = if (y >= x) y else x

/**
 * A corner's radii: `x` along the horizontal edge, `y` along the vertical one. Equal for a circular
 * corner; a used percentage of a rectangle gives an elliptical one. Negative radii
 * are 0.
 */
internal class CornerRadius(x: Double, y: Double) {
  val x: Double = swiftMax(x, 0.0)
  val y: Double = swiftMax(y, 0.0)

  constructor(r: Double) : this(r, r)

  val isZero: Boolean get() = x == 0.0 || y == 0.0

  override fun equals(other: Any?): Boolean = other is CornerRadius && x == other.x && y == other.y

  // + 0.0 makes -0 hash as 0, which it equals.
  override fun hashCode(): Int = 31 * (x + 0.0).hashCode() + (y + 0.0).hashCode()

  override fun toString(): String = "CornerRadius($x, $y)"

  companion object {
    val ZERO = CornerRadius(0.0)
  }
}

/** A rectangle in points: the padding box of [BoxGeometry.inner]. */
internal data class Rect(val x: Double, val y: Double, val width: Double, val height: Double)

internal class BoxGeometry(
  width: Double,
  height: Double,
  widths: List<Double> = listOf(0.0, 0.0, 0.0, 0.0),
  radii: List<CornerRadius> = List(4) { CornerRadius.ZERO },
) {
  /** Sides in CSS order. */
  enum class Side { TOP, RIGHT, BOTTOM, LEFT }

  /** Corners in CSS order. */
  enum class Corner { TOP_LEFT, TOP_RIGHT, BOTTOM_RIGHT, BOTTOM_LEFT }

  val width: Double = swiftMax(width, 0.0)
  val height: Double = swiftMax(height, 0.0)

  /** Border widths: top, right, bottom, left. */
  val widths: List<Double> = List(4) { swiftMax(widths.getOrElse(it) { 0.0 }, 0.0) }

  /**
   * The radii of the outer border edge as drawn: top-left, top-right, bottom-right, bottom-left,
   * scaled down where they don't fit (§5.5).
   */
  val radii: List<CornerRadius> = fit(List(4) { radii.getOrElse(it) { CornerRadius.ZERO } }, this.width, this.height)

  /** One width, one radius, circular corners: what a platform's single layer border draws. */
  val isUniform: Boolean
    get() = allSame(widths) && allSame(radii.map { it.x }) && radii.all { it.x == it.y }

  /**
   * The radii of the inner border edge (the padding edge): each outer radius less the adjacent
   * border width, per axis, never below 0 (§5.2).
   */
  val innerRadii: List<CornerRadius>
    get() {
      val t = widths[0]
      val r = widths[1]
      val b = widths[2]
      val l = widths[3]
      return listOf(
        CornerRadius(radii[0].x - l, radii[0].y - t),
        CornerRadius(radii[1].x - r, radii[1].y - t),
        CornerRadius(radii[2].x - r, radii[2].y - b),
        CornerRadius(radii[3].x - l, radii[3].y - b),
      ).map { if (it.isZero) CornerRadius.ZERO else it }
    }

  /** The padding box: the border box less the border widths (empty when they meet). */
  val inner: Rect
    get() {
      val x = swiftMin(widths[3], width)
      val y = swiftMin(widths[0], height)
      return Rect(x, y, swiftMax(width - widths[1] - x, 0.0), swiftMax(height - widths[2] - y, 0.0))
    }

  override fun equals(other: Any?): Boolean =
    other is BoxGeometry && width == other.width && height == other.height &&
      (0 until 4).all { widths[it] == other.widths[it] } && radii == other.radii

  override fun hashCode(): Int {
    var h = (width + 0.0).hashCode()
    h = 31 * h + (height + 0.0).hashCode()
    for (w in widths) h = 31 * h + (w + 0.0).hashCode()
    return 31 * h + radii.hashCode()
  }

  override fun toString(): String = "BoxGeometry(width=$width, height=$height, widths=$widths, radii=$radii)"

  companion object {
    /**
     * CSS Backgrounds 3 §5.5: if the radii on a side add up to more than the side, every radius is
     * scaled by the smallest such ratio. A corner with one zero radius is square.
     */
    fun fit(r: List<CornerRadius>, width: Double, height: Double): List<CornerRadius> {
      val rr = r.map { if (it.isZero) CornerRadius.ZERO else it }
      // (length, sum) per side.
      val sums = listOf(
        width to rr[0].x + rr[1].x,
        height to rr[1].y + rr[2].y,
        width to rr[3].x + rr[2].x,
        height to rr[0].y + rr[3].y,
      )
      val f = sums.fold(1.0) { f, (length, sum) -> if (sum > 0) swiftMin(f, length / sum) else f }
      return if (f < 1) rr.map { CornerRadius(it.x * f, it.y * f) } else rr
    }

    /** Swift's `Set(xs).count == 1` for `Double`s: one value, by IEEE equality (a NaN is never the same). */
    private fun allSame(xs: List<Double>): Boolean = xs.isNotEmpty() && xs.all { it == xs[0] }
  }
}
