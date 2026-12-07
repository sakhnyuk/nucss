// The Kotlin side of ios/Paint/Shadows.swift: the paths of `box-shadow`, platform-independent. The layers (`ShadowPainter`) become
// Canvas drawing in the Android painter (BoxDrawable.kt). Dropped, as in the Swift: the transition
// of a shadow list. The outer mask (`outerMask`, a ring from far outside to the outer edge)
// is not a path here: the painter clips out the box's outer edge instead, the same region.
//
// An outer shadow is the box grown by its spread and moved by its offset, drawn outside the border
// edge only (CSS never shows it under the box); an `inset` one is a frame around the padding box
// shrunk by the spread and moved by the offset, its shadow falling inward, drawn inside the padding
// edge. Both follow the corners' radii, grown or shrunk by `spread`.

package com.margelo.nitro.css.paint

import kotlin.math.abs
import kotlin.math.max

internal object ShadowPaths {
  /** A shadow's shape: the box grown by its spread and offset (outer), or the frame around its hole. */
  fun path(g: BoxGeometry, s: Shadow, continuous: Boolean): BoxPath =
    if (s.inset) insetPath(g, s, continuous) else spread(g, s.spread.toDouble(), s.x.toDouble(), s.y.toDouble(), continuous)

  /** How far outside the box a shadow reaches. */
  fun reach(s: Shadow): Double = (abs(s.x) + abs(s.y) + 2 * max(s.blur, 0f) + abs(s.spread)).toDouble()

  /**
   * An outer shadow's shape in pixels, for the nine-slice mask (ShadowSlices.kt): the same rectangle
   * [spread] builds, at `scale` pixels a point, with its radii.
   */
  fun shape(g: BoxGeometry, s: Shadow, continuous: Boolean, scale: Double): ShadowShape {
    val spread = s.spread.toDouble()
    val w = max(g.width + 2 * spread, 0.0)
    val h = max(g.height + 2 * spread, 0.0)
    val radii = g.radii.map { if (it.isZero) CornerRadius.ZERO else CornerRadius(max(it.x + spread, 0.0), max(it.y + spread, 0.0)) }
    val x = s.x.toDouble()
    val y = s.y.toDouble()
    return ShadowShape(
      ((x - spread) * scale).toFloat(),
      ((y - spread) * scale).toFloat(),
      ((x - spread + w) * scale).toFloat(),
      ((y - spread + h) * scale).toFloat(),
      radii.map { CornerRadius(it.x * scale, it.y * scale) },
      continuous,
    )
  }

  /**
   * An inset shadow's path: a frame around the padding box, shrunk by the spread and moved by the
   * offset. Filled by the non-zero rule: the hole, clockwise inside a rectangle drawn the other way
   * round, is cut out.
   */
  fun insetPath(g: BoxGeometry, s: Shadow, continuous: Boolean): BoxPath {
    val hole = inner(g, s.spread.toDouble(), s.x.toDouble(), s.y.toDouble(), continuous)
    val reach = reach(s) + 8
    val minX = -reach
    val minY = -reach
    val maxX = g.width + reach
    val maxY = g.height + reach
    val ring = BoxPath()
    ring.moveTo(PathPoint(minX, minY))
    ring.lineTo(PathPoint(minX, maxY))
    ring.lineTo(PathPoint(maxX, maxY))
    ring.lineTo(PathPoint(maxX, minY))
    ring.close()
    ring.addPath(hole)
    return ring
  }

  /**
   * The outer edge grown by `s` (shrunk when negative) and moved by `(x, y)`: the radii grow with it,
   * a square corner stays square (CSS Backgrounds 3 §7.1.1, simplified as the Swift does).
   */
  fun spread(g: BoxGeometry, s: Double, x: Double, y: Double, continuous: Boolean): BoxPath {
    val w = max(g.width + 2 * s, 0.0)
    val h = max(g.height + 2 * s, 0.0)
    val radii = g.radii.map { if (it.isZero) CornerRadius.ZERO else CornerRadius(max(it.x + s, 0.0), max(it.y + s, 0.0)) }
    return BoxPaths.rect(x - s, y - s, w, h, radii, continuous)
  }

  /** The padding edge shrunk by `s` and moved by `(x, y)`: the hole an inset shadow falls into. */
  fun inner(g: BoxGeometry, s: Double, x: Double, y: Double, continuous: Boolean): BoxPath {
    val i = g.inner
    val w = max(i.width - 2 * s, 0.0)
    val h = max(i.height - 2 * s, 0.0)
    val radii = g.innerRadii.map { if (it.isZero) CornerRadius.ZERO else CornerRadius(max(it.x - s, 0.0), max(it.y - s, 0.0)) }
    return BoxPaths.rect(i.x + s + x, i.y + s + y, w, h, radii, continuous)
  }
}
