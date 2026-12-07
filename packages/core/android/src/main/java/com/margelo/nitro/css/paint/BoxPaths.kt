// The Kotlin side of ios/Paint/BoxPaths.swift. Unlike the Swift: a path is a platform-independent [BoxPath] (moves, lines, cubics, closes)
// that the Android painter turns into an `android.graphics.Path` (scaled from dp to pixels); a
// CGPath's `contains` has no counterpart (only the tests need it). The geometry is the same.
//
// The paths of a CSS box (CSS Backgrounds 3 §4, §5): its outer and inner edges with
// their corners, and the region each border side fills. Every path has the same elements whatever
// the radii and the border widths — a corner is always one cubic Bézier (`round`) or three
// (`squircle`), also a square one, whose points then sit at the corner (for radius transitions on
// iOS; kept here so the paths stay the Swift ones).

package com.margelo.nitro.css.paint

import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sin
import kotlin.math.sqrt
import kotlin.math.tan

/** A point, dp (points), origin at the border box's top-left corner. */
internal data class PathPoint(val x: Double, val y: Double) {
  companion object {
    val ZERO = PathPoint(0.0, 0.0)
  }
}

/** One cubic Bézier segment: its two control points and its end. */
internal data class Cubic(val c1: PathPoint, val c2: PathPoint, val to: PathPoint)

/** One element of a [BoxPath]. */
internal sealed class PathOp {
  data class Move(val p: PathPoint) : PathOp()

  data class Line(val p: PathPoint) : PathOp()

  data class Curve(val c: Cubic) : PathOp()

  data object Close : PathOp()
}

/**
 * An edge of a box as the painter hands it to the platform: a rounded rectangle, which the platform knows the shape
 * of, or an outline it can only take as a path.
 */
internal sealed class BoxShape {
  /** A rectangle with elliptical corners; `radii`: top-left, top-right, bottom-right, bottom-left. */
  data class RoundRect(val rect: Rect, val radii: List<CornerRadius>) : BoxShape()

  class Outline(val path: BoxPath) : BoxShape()

  val isEmpty: Boolean
    get() = when (this) {
      is RoundRect -> !(rect.width > 0 && rect.height > 0)
      is Outline -> path.isEmpty
    }
}

/** What draws a [BoxPath]: an `android.graphics.Path` on Android, a recorder in the tests. */
internal interface PathSink {
  fun moveTo(x: Double, y: Double)

  fun lineTo(x: Double, y: Double)

  fun cubicTo(x1: Double, y1: Double, x2: Double, y2: Double, x: Double, y: Double)

  fun close()
}

/** A path of moves, lines, cubics and closes (CGMutablePath's subset the box paths use). */
internal class BoxPath {
  val ops: MutableList<PathOp> = ArrayList()

  val isEmpty: Boolean get() = ops.isEmpty()

  fun moveTo(p: PathPoint) {
    ops.add(PathOp.Move(p))
  }

  /** As CGMutablePath: a line with no current point starts the path there. */
  fun lineTo(p: PathPoint) {
    ops.add(if (ops.isEmpty()) PathOp.Move(p) else PathOp.Line(p))
  }

  fun curveTo(c: Cubic) {
    ops.add(PathOp.Curve(c))
  }

  fun close() {
    if (ops.isNotEmpty()) ops.add(PathOp.Close)
  }

  fun addPath(other: BoxPath) {
    ops.addAll(other.ops)
  }

  fun add(c: CornerCurve) {
    for (s in c.segments) curveTo(s)
  }

  /** The same path moved by `(dx, dy)`. */
  fun translated(dx: Double, dy: Double): BoxPath {
    if (dx == 0.0 && dy == 0.0) return this
    fun m(p: PathPoint) = PathPoint(p.x + dx, p.y + dy)
    val out = BoxPath()
    for (op in ops) {
      out.ops.add(
        when (op) {
          is PathOp.Move -> PathOp.Move(m(op.p))
          is PathOp.Line -> PathOp.Line(m(op.p))
          is PathOp.Curve -> PathOp.Curve(Cubic(m(op.c.c1), m(op.c.c2), m(op.c.to)))
          PathOp.Close -> PathOp.Close
        },
      )
    }
    return out
  }

  /** Hands the elements to `sink`, each coordinate times `scale`. */
  fun replay(sink: PathSink, scale: Double = 1.0) {
    for (op in ops) {
      when (op) {
        is PathOp.Move -> sink.moveTo(op.p.x * scale, op.p.y * scale)
        is PathOp.Line -> sink.lineTo(op.p.x * scale, op.p.y * scale)
        is PathOp.Curve ->
          sink.cubicTo(
            op.c.c1.x * scale, op.c.c1.y * scale, op.c.c2.x * scale, op.c.c2.y * scale, op.c.to.x * scale,
            op.c.to.y * scale,
          )
        PathOp.Close -> sink.close()
      }
    }
  }

  /** One letter per element (`m`, `l`, `c`, `z`), as the Swift tests compare paths. */
  val elements: String
    get() = ops.joinToString("") {
      when (it) {
        is PathOp.Move -> "m"
        is PathOp.Line -> "l"
        is PathOp.Curve -> "c"
        PathOp.Close -> "z"
      }
    }

  /** The length of the path (each cubic flattened in 24 pieces), `BorderPieces.length(of:)`. */
  fun length(): Double {
    var total = 0.0
    var start = PathPoint.ZERO
    var last = PathPoint.ZERO
    fun dist(a: PathPoint, b: PathPoint) = hypot(b.x - a.x, b.y - a.y)
    for (op in ops) {
      when (op) {
        is PathOp.Move -> {
          last = op.p
          start = last
        }
        is PathOp.Line -> {
          total += dist(last, op.p)
          last = op.p
        }
        is PathOp.Curve -> {
          val (c1, c2, to) = op.c
          var prev = last
          for (k in 1..24) {
            val t = k / 24.0
            val m = 1 - t
            val q = PathPoint(
              m * m * m * last.x + 3 * m * m * t * c1.x + 3 * m * t * t * c2.x + t * t * t * to.x,
              m * m * m * last.y + 3 * m * m * t * c1.y + 3 * m * t * t * c2.y + t * t * t * to.y,
            )
            total += dist(prev, q)
            prev = q
          }
          last = to
        }
        PathOp.Close -> {
          total += dist(last, start)
          last = start
        }
      }
    }
    return total
  }
}

/**
 * A corner of an outline, clockwise: from its start on the edge before it to its end on the edge
 * after it.
 */
internal data class CornerCurve(val start: PathPoint, val segments: List<Cubic>) {
  val end: PathPoint get() = segments.lastOrNull()?.to ?: start

  /** The point at `u` (0…1 over the whole corner). */
  fun point(u: Double): PathPoint {
    val n = segments.size
    if (n == 0) return start
    val x = min(max(u, 0.0), 1.0) * n
    val i = min(x.toInt(), n - 1)
    val t = x - i
    val p0 = if (i == 0) start else segments[i - 1].to
    val s = segments[i]
    val mt = 1 - t
    val a = mt * mt * mt
    val b = 3 * mt * mt * t
    val c = 3 * mt * t * t
    val d = t * t * t
    return PathPoint(a * p0.x + b * s.c1.x + c * s.c2.x + d * s.to.x, a * p0.y + b * s.c1.y + c * s.c2.y + d * s.to.y)
  }

  /**
   * The corner cut at `u` into the part before and the part after, each with as many segments as
   * the corner: the segment `u` falls in is split (de Casteljau), and each part is padded with
   * segments that stay at the cut.
   */
  fun split(u: Double): Pair<CornerCurve, CornerCurve> {
    val n = segments.size
    if (n == 0) return this to this
    val x = min(max(u, 0.0), 1.0) * n
    val i = min(x.toInt(), n - 1)
    val t = x - i
    val p0 = if (i == 0) start else segments[i - 1].to
    val s = segments[i]
    fun mix(a: PathPoint, b: PathPoint) = PathPoint(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
    val ab = mix(p0, s.c1)
    val bc = mix(s.c1, s.c2)
    val cd = mix(s.c2, s.to)
    val abc = mix(ab, bc)
    val bcd = mix(bc, cd)
    val m = mix(abc, bcd)
    val stay = Cubic(m, m, m)
    val before = segments.subList(0, i) + Cubic(ab, abc, m) + List(n - i - 1) { stay }
    val after = List(i) { stay } + Cubic(bcd, cd, s.to) + segments.subList(i + 1, n)
    return CornerCurve(start, before) to CornerCurve(m, after)
  }

  /** The same corner run the other way. */
  val reversed: CornerCurve
    get() {
      val points = listOf(start) + segments.map { it.to }
      val segs = ArrayList<Cubic>(segments.size)
      for (k in segments.indices.reversed()) segs.add(Cubic(segments[k].c2, segments[k].c1, points[k]))
      return CornerCurve(end, segs)
    }
}

internal object BoxPaths {
  /**
   * The corners of a rectangle with radii `r` (top-left, top-right, bottom-right, bottom-left), in
   * that order, each clockwise.
   */
  fun corners(x: Double, y: Double, w: Double, h: Double, r: List<CornerRadius>, continuous: Boolean): List<CornerCurve> =
    if (continuous) continuousCorners(x, y, w, h, r) else roundCorners(x, y, w, h, r)

  /**
   * A quarter ellipse per corner as one cubic: the control points 4/3 (√2 − 1) of a radius from the
   * ends; a square corner is one cubic at the corner point.
   */
  private fun roundCorners(x: Double, y: Double, w: Double, h: Double, r: List<CornerRadius>): List<CornerCurve> {
    val k = 0.5522847498307936
    fun pt(px: Double, py: Double) = PathPoint(px, py)
    val tl = r[0]
    val tr = r[1]
    val br = r[2]
    val bl = r[3]
    return listOf(
      CornerCurve(pt(x, y + tl.y), listOf(Cubic(pt(x, y + tl.y - k * tl.y), pt(x + tl.x - k * tl.x, y), pt(x + tl.x, y)))),
      CornerCurve(
        pt(x + w - tr.x, y),
        listOf(Cubic(pt(x + w - tr.x + k * tr.x, y), pt(x + w, y + tr.y - k * tr.y), pt(x + w, y + tr.y))),
      ),
      CornerCurve(
        pt(x + w, y + h - br.y),
        listOf(Cubic(pt(x + w, y + h - br.y + k * br.y), pt(x + w - br.x + k * br.x, y + h), pt(x + w - br.x, y + h))),
      ),
      CornerCurve(
        pt(x + bl.x, y + h),
        listOf(Cubic(pt(x + bl.x - k * bl.x, y + h), pt(x, y + h - bl.y + k * bl.y), pt(x, y + h - bl.y))),
      ),
    )
  }

  /** A corner of [continuousCorners]: its point, the incoming and outgoing directions, its radii. */
  private class Corner(
    val px: Double, val py: Double, val ux: Double, val uy: Double, val vx: Double, val vy: Double, val r: CornerRadius,
  )

  /** UIKit's own continuous corner (its Bézier, as measured), in unit radii (`back`, `out`). */
  private val uikitCorner: List<List<Pair<Double, Double>>> = listOf(
    listOf(1.08849323 to 0.0, 0.86840689 to 0.0, 0.63149399 to 0.07491100),
    listOf(0.37282392 to 0.16330300, 0.16330300 to 0.37282392, 0.07491100 to 0.63149399),
    listOf(0.0 to 0.86840689, 0.0 to 1.08849323, 0.0 to 1.52866483),
  )

  private const val FULL_SMOOTHING = 0.52866483

  /**
   * `corner-shape: squircle`: each rounded corner is the continuous corner of iOS's
   * `cornerCurve = .continuous` — UIKit's own Bézier, which leaves each edge 1.529 radii from the
   * corner. With less room than that, the radius stays and the smoothing shrinks (corner smoothing
   * as Figma describes it, "Desperately seeking squircles"); stretched per axis for elliptical radii.
   * Three cubics per corner; a square one is three at the corner point.
   */
  private fun continuousCorners(x: Double, y: Double, w: Double, h: Double, r: List<CornerRadius>): List<CornerCurve> {
    val corners = listOf(
      Corner(x, y, 0.0, -1.0, 1.0, 0.0, r[0]),
      Corner(x + w, y, 1.0, 0.0, 0.0, 1.0, r[1]),
      Corner(x + w, y + h, 0.0, 1.0, -1.0, 0.0, r[2]),
      Corner(x, y + h, -1.0, 0.0, 0.0, -1.0, r[3]),
    )
    fun pt(c: Corner, back: Double, out: Double): PathPoint {
      val b = (if (c.ux != 0.0) c.r.x else c.r.y) * back
      val o = (if (c.vx != 0.0) c.r.x else c.r.y) * out
      return PathPoint(c.px - c.ux * b + c.vx * o, c.py - c.uy * b + c.vy * o)
    }
    fun smoothing(c: Corner): Double =
      max(0.0, minOf(FULL_SMOOTHING, (w / 2) / max(c.r.x, 0.001) - 1, (h / 2) / max(c.r.y, 0.001) - 1))
    return corners.map { c ->
      if (c.r.isZero) {
        val at = PathPoint(c.px, c.py)
        CornerCurve(at, List(3) { Cubic(at, at, at) })
      } else {
        val s = smoothing(c)
        val curves = if (s >= FULL_SMOOTHING - 1e-6) uikitCorner else smoothedSegments(s)
        CornerCurve(
          pt(c, 1 + s, 0.0),
          curves.map { q -> Cubic(pt(c, q[0].first, q[0].second), pt(c, q[1].first, q[1].second), pt(c, q[2].first, q[2].second)) },
        )
      }
    }
  }

  /** The corner in unit radii, from the incoming edge to the outgoing one (`back`, `out`), smoothing `s`. */
  private fun smoothedSegments(s: Double): List<List<Pair<Double, Double>>> {
    val deg = Math.PI / 180
    val total = 1 + s
    val arcMeasure = 90 * (1 - s)
    val arcLength = sin(arcMeasure / 2 * deg) * sqrt(2.0)
    val alpha = (90 - arcMeasure) / 2
    val p34 = tan(alpha / 2 * deg)
    val beta = 45 * s
    val cc = p34 * cos(beta * deg)
    val dd = cc * tan(beta * deg)
    val bb = (total - arcLength - cc - dd) / 3
    val aa = 2 * bb
    val p0 = (total - aa - bb - cc) to dd
    val p3 = dd to (total - aa - bb - cc)
    // The arc around (1, 1), radius 1, as one cubic: tangents at its ends, 4/3 tan(θ/4).
    val theta = arcMeasure * deg
    val k = 4.0 / 3.0 * tan(theta / 4)
    fun tangent(q: Pair<Double, Double>): Pair<Double, Double> {
      var t = -(q.second - 1) to (q.first - 1)
      if (t.first * (p3.first - p0.first) + t.second * (p3.second - p0.second) < 0) t = -t.first to -t.second
      return t
    }
    val t0 = tangent(p0)
    val t3 = tangent(p3)
    return listOf(
      listOf((total - aa) to 0.0, (total - aa - bb) to 0.0, p0),
      listOf((p0.first + k * t0.first) to (p0.second + k * t0.second), (p3.first - k * t3.first) to (p3.second - k * t3.second), p3),
      listOf(0.0 to (total - aa - bb), 0.0 to (total - aa), 0.0 to total),
    )
  }

  /** A rectangle with its corners, clockwise from the top-left corner's end on the top edge. */
  fun rect(x: Double, y: Double, w: Double, h: Double, r: List<CornerRadius>, continuous: Boolean): BoxPath {
    val p = BoxPath()
    if (!(w > 0 && h > 0)) return p
    val c = corners(x, y, w, h, r, continuous)
    p.moveTo(c[0].end)
    for (k in intArrayOf(1, 2, 3, 0)) {
      p.lineTo(c[k].start)
      p.add(c[k])
    }
    p.close()
    return p
  }

  /**
   * The rectangle of [rect] as the shape the platform takes: a rounded rectangle when its corners are CSS's quarter
   * ellipses (square ones too), an outline for continuous corners (`squircle`) and for an empty rectangle.
   */
  fun shape(x: Double, y: Double, w: Double, h: Double, r: List<CornerRadius>, continuous: Boolean): BoxShape =
    if (continuous || !(w > 0 && h > 0)) BoxShape.Outline(rect(x, y, w, h, r, continuous)) else BoxShape.RoundRect(Rect(x, y, w, h), r)

  /** The outer edge of a box. */
  fun outer(g: BoxGeometry, continuous: Boolean): BoxPath = rect(0.0, 0.0, g.width, g.height, g.radii, continuous)

  /** The outer edge as a shape. */
  fun outerShape(g: BoxGeometry, continuous: Boolean): BoxShape = shape(0.0, 0.0, g.width, g.height, g.radii, continuous)

  /** The inner edge of the border (the padding edge) as a shape. */
  fun innerShape(g: BoxGeometry, continuous: Boolean): BoxShape {
    val i = g.inner
    return shape(i.x, i.y, i.width, i.height, g.innerRadii, continuous)
  }

  /** The inner edge of its border (the padding edge). */
  fun inner(g: BoxGeometry, continuous: Boolean): BoxPath {
    val i = g.inner
    return rect(i.x, i.y, i.width, i.height, g.innerRadii, continuous)
  }

  /** The whole border: the outer edge and the inner one (filled even-odd). */
  fun ring(g: BoxGeometry, continuous: Boolean): BoxPath {
    val p = BoxPath()
    p.addPath(outer(g, continuous))
    p.addPath(inner(g, continuous))
    return p
  }

  /**
   * The region the border sides `sides` fill, one closed outline per side. Neighbouring sides meet
   * along the line from the outer corner of the box to the inner corner of the padding box (CSS
   * draws the join there); each corner's curve, outer and inner, is cut where that line crosses it.
   */
  fun sides(g: BoxGeometry, sides: List<BoxGeometry.Side>, continuous: Boolean): BoxPath {
    val p = BoxPath()
    if (!(g.width > 0 && g.height > 0)) return p
    val i = g.inner
    val outerCorners = corners(0.0, 0.0, g.width, g.height, g.radii, continuous)
    val innerCorners = corners(i.x, i.y, i.width, i.height, g.innerRadii, continuous)
    val o = outerPoints(g)
    val n = innerPoints(g)
    // Each corner, outer and inner, cut at the join of its two sides.
    val outerCuts = (0 until 4).map { k -> outerCorners[k].split(crossing(outerCorners[k], o[k], n[k])) }
    val innerCuts = (0 until 4).map { k -> innerCorners[k].split(crossing(innerCorners[k], o[k], n[k])) }
    for (side in sides) {
      // Side k runs from corner k to corner k+1 (top: top-left → top-right), clockwise.
      val a = side.ordinal
      val b = (side.ordinal + 1) % 4
      val aOuterAfter = outerCuts[a].second
      val bOuterBefore = outerCuts[b].first
      val bInnerBefore = innerCuts[b].first
      val aInnerAfter = innerCuts[a].second
      p.moveTo(aOuterAfter.start)
      p.add(aOuterAfter)
      p.lineTo(bOuterBefore.start)
      p.add(bOuterBefore)
      p.lineTo(bInnerBefore.end)
      p.add(bInnerBefore.reversed)
      p.lineTo(aInnerAfter.end)
      p.add(aInnerAfter.reversed)
      p.close()
    }
    return p
  }

  /** The border box's corners, clockwise from the top-left. */
  fun outerPoints(g: BoxGeometry): List<PathPoint> =
    listOf(PathPoint(0.0, 0.0), PathPoint(g.width, 0.0), PathPoint(g.width, g.height), PathPoint(0.0, g.height))

  /** The padding box's corners, clockwise from the top-left. */
  fun innerPoints(g: BoxGeometry): List<PathPoint> {
    val i = g.inner
    return listOf(
      PathPoint(i.x, i.y), PathPoint(i.x + i.width, i.y), PathPoint(i.x + i.width, i.y + i.height), PathPoint(i.x, i.y + i.height),
    )
  }

  /**
   * Where along `c` (0…1) the line through `a` and `b` crosses it: the corner's curve runs from one
   * side of the line to the other. A line the curve stays on one side of — a side without a border
   * gives its whole corner to the other — cuts it at the end nearer the line.
   */
  fun crossing(c: CornerCurve, a: PathPoint, b: PathPoint): Double {
    val dx = b.x - a.x
    val dy = b.y - a.y
    fun f(u: Double): Double {
      val q = c.point(u)
      return dx * (q.y - a.y) - dy * (q.x - a.x)
    }
    val f0 = f(0.0)
    val f1 = f(1.0)
    if (f0 == 0.0) return 0.0
    if (f1 == 0.0) return 1.0
    if ((f0 > 0) == (f1 > 0)) return if (abs(f0) <= abs(f1)) 0.0 else 1.0
    var lo = 0.0
    var hi = 1.0
    repeat(40) {
      val mid = (lo + hi) / 2
      if ((f(mid) > 0) == (f0 > 0)) lo = mid else hi = mid
    }
    return (lo + hi) / 2
  }
}
