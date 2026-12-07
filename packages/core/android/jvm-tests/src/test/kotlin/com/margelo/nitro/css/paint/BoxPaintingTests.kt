// The platform-independent part of the Android box painter: BoxPaths.kt, BorderPieces.kt,
// ShadowPaths.kt, Backgrounds.kt.
//
// The `BoxPathsTests` suite of ios/Paint/Tests/BoxGeometryTests.swift and the
// geometry checks of ios/Paint/Tests/PaintTests.swift (`dashedSidesAreStrokesWithFittedDashes`,
// `opaqueSRGBStopsAreNotDensified`, `gradientGeometryAsCoreAnimationTakesIt`), plus checks of the
// shading, the outline's geometry, the shadow paths and the tile runs. A path's `contains` is
// CGPath's there; here the path is flattened and tested even-odd / non-zero (`filled`).

package com.margelo.nitro.css.paint

import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** The path as polygons (each cubic in 32 pieces). */
private fun polygons(p: BoxPath): List<List<PathPoint>> {
  val out = ArrayList<MutableList<PathPoint>>()
  var current: MutableList<PathPoint>? = null
  var last = PathPoint.ZERO
  for (op in p.ops) {
    when (op) {
      is PathOp.Move -> {
        current = mutableListOf(op.p)
        out.add(current)
        last = op.p
      }
      is PathOp.Line -> {
        current!!.add(op.p)
        last = op.p
      }
      is PathOp.Curve -> {
        val (c1, c2, to) = op.c
        for (k in 1..32) {
          val t = k / 32.0
          val m = 1 - t
          current!!.add(
            PathPoint(
              m * m * m * last.x + 3 * m * m * t * c1.x + 3 * m * t * t * c2.x + t * t * t * to.x,
              m * m * m * last.y + 3 * m * m * t * c1.y + 3 * m * t * t * c2.y + t * t * t * to.y,
            ),
          )
        }
        last = to
      }
      PathOp.Close -> {}
    }
  }
  return out
}

/** The winding number of the path around `(x, y)`. */
private fun winding(p: BoxPath, x: Double, y: Double): Int {
  var w = 0
  for (poly in polygons(p)) {
    for (i in poly.indices) {
      val a = poly[i]
      val b = poly[(i + 1) % poly.size]
      if (a.y <= y) {
        if (b.y > y && (b.x - a.x) * (y - a.y) - (x - a.x) * (b.y - a.y) > 0) w++
      } else if (b.y <= y && (b.x - a.x) * (y - a.y) - (x - a.x) * (b.y - a.y) < 0) {
        w--
      }
    }
  }
  return w
}

/** Whether the pixel at `(x, y)` (its center) is inside a path filled even-odd, as the painter's border pieces fill. */
private fun filled(p: BoxPath): (Int, Int) -> Boolean = { x, y -> winding(p, x + 0.5, y + 0.5) % 2 != 0 }

private fun contains(p: BoxPath, x: Double, y: Double) = winding(p, x, y) != 0

/** Whether a point is inside a rounded rectangle: inside the rectangle and not outside a corner's quarter ellipse. */
private fun inRoundRect(s: BoxShape.RoundRect, x: Double, y: Double): Boolean {
  val r = s.rect
  if (x < r.x || y < r.y || x > r.x + r.width || y > r.y + r.height) return false
  // Each corner's center, by its radii: top-left, top-right, bottom-right, bottom-left.
  val centers = listOf(
    Triple(r.x + s.radii[0].x, r.y + s.radii[0].y, -1 to -1), Triple(r.x + r.width - s.radii[1].x, r.y + s.radii[1].y, 1 to -1),
    Triple(r.x + r.width - s.radii[2].x, r.y + r.height - s.radii[2].y, 1 to 1), Triple(r.x + s.radii[3].x, r.y + r.height - s.radii[3].y, -1 to 1),
  )
  for ((i, c) in centers.withIndex()) {
    val (cx, cy, side) = c
    val radius = s.radii[i]
    if (radius.isZero) continue
    val dx = (x - cx) * side.first
    val dy = (y - cy) * side.second
    if (dx > 0 && dy > 0 && (dx / radius.x) * (dx / radius.x) + (dy / radius.y) * (dy / radius.y) > 1) return false
  }
  return true
}

private fun srgb(r: Int, g: Int, b: Int, a: Int = 255) = ColorInSpace(ColorSpaceCode.SRGB, ColorMath.srgb8(r, g, b, a))

class BoxPathsTests {
  /**
   * Every corner keeps its elements whatever its radius — a square corner, a round one, a squircle
   * — and so does every border side, whatever the radii and the widths.
   */
  @Test
  fun aBoxPathHasTheSameElementsWhateverItsRadii() = expecting {
    val some = listOf(CornerRadius(4.0), CornerRadius(28.0), CornerRadius.ZERO, CornerRadius(10.0, 20.0))
    val none = List(4) { CornerRadius.ZERO }
    for (continuous in listOf(false, true)) {
      val a = BoxPaths.rect(0.0, 0.0, 100.0, 100.0, some, continuous)
      val b = BoxPaths.rect(0.0, 0.0, 100.0, 100.0, none, continuous)
      that(a.elements == b.elements) { "continuous $continuous" }
      val g1 = BoxGeometry(100.0, 80.0, listOf(2.0, 6.0, 2.0, 0.0), some)
      val g2 = BoxGeometry(100.0, 80.0, listOf(8.0, 1.0, 0.0, 3.0), none)
      val S = BoxGeometry.Side.entries
      for (sides in listOf(listOf(S[0]), listOf(S[3], S[1]), listOf(S[0], S[1], S[2]))) {
        that(BoxPaths.sides(g1, sides, continuous).elements == BoxPaths.sides(g2, sides, continuous).elements) { "$sides" }
      }
    }
  }

  /**
   * The sides of a border are cut along the line from the box's corner to the padding box's corner,
   * also through a rounded corner, and together they fill the ring.
   */
  @Test
  fun borderSidesMeetAtTheCornerJoins() = expecting {
    val g = BoxGeometry(100.0, 100.0, listOf(10.0, 30.0, 10.0, 30.0), List(4) { CornerRadius(40.0) })
    val S = BoxGeometry.Side.entries
    val top = filled(BoxPaths.sides(g, listOf(S[0]), false))
    val right = filled(BoxPaths.sides(g, listOf(S[1]), false))
    val rest = filled(BoxPaths.sides(g, listOf(S[2], S[3]), false))
    val ring = filled(BoxPaths.ring(g, false))
    // The join of the top-right corner runs from (100, 0) to (70, 10): above it the top side, below it the right one.
    that(top(60, 3) && !right(60, 3))
    that(right(90, 30) && !top(90, 30))
    for ((x, y) in listOf(50 to 4, 95 to 50, 60 to 3, 90 to 30, 75 to 8, 85 to 15)) {
      that(ring(x, y) == (top(x, y) || right(x, y) || rest(x, y))) { "($x, $y)" }
    }
    that(!top(50, 50) && !right(50, 50)) { "the padding box is not the border" }
  }

  @Test
  fun aRoundedRectStaysInsideItsCorners() = expecting {
    val p = BoxPaths.rect(0.0, 0.0, 100.0, 60.0, List(4) { CornerRadius(20.0) }, false)
    that(!contains(p, 1.0, 1.0)) { "the corner is cut" }
    that(contains(p, 50.0, 1.0) && contains(p, 1.0, 30.0))
    that(BoxPaths.rect(0.0, 0.0, 0.0, 10.0, List(4) { CornerRadius.ZERO }, false).isEmpty)
  }

  @Test
  fun aBoxWithCssCornersIsARoundedRectToThePlatform() = expecting {
    // Radii that differ per corner and per axis, a border of four widths: still a rectangle with elliptical corners.
    val radii = listOf(CornerRadius(20.0, 10.0), CornerRadius(8.0), CornerRadius.ZERO, CornerRadius(30.0, 12.0))
    val g = BoxGeometry(200.0, 100.0, listOf(2.0, 4.0, 6.0, 8.0), radii)
    val outer = BoxPaths.outerShape(g, continuous = false) as? BoxShape.RoundRect
    that(outer != null && outer.rect == Rect(0.0, 0.0, 200.0, 100.0) && outer.radii == g.radii) { "outer: ${BoxPaths.outerShape(g, false)}" }
    val inner = BoxPaths.innerShape(g, continuous = false) as? BoxShape.RoundRect
    that(inner != null && inner.rect == g.inner && inner.radii == g.innerRadii) { "inner: ${BoxPaths.innerShape(g, false)}" }
    // A layer's clip, for each box it may clip to.
    val boxes = LayerBoxes(g, List(4) { 0.0 }, continuous = false)
    for (clip in listOf(CssLayerClip.BORDER_BOX, CssLayerClip.PADDING_BOX, CssLayerClip.CONTENT_BOX)) {
      val (rect, r) = boxes.box(clip.code)
      val shape = boxes.shape(clip.code) as? BoxShape.RoundRect
      that(shape != null && shape.rect == rect && shape.radii == r) { "$clip: ${boxes.shape(clip.code)}" }
    }
    // A box without radii too: its corners are square ones of the same shape.
    that(BoxPaths.outerShape(BoxGeometry(50.0, 50.0), continuous = false) is BoxShape.RoundRect)
  }

  @Test
  fun aSquircleAndAnEmptyBoxStayOutlines() = expecting {
    val g = BoxGeometry(200.0, 100.0, radii = List(4) { CornerRadius(20.0) })
    val squircle = BoxPaths.outerShape(g, continuous = true) as? BoxShape.Outline
    that(squircle != null && !squircle.isEmpty) { "a squircle is not a rounded rectangle" }
    // The border covers the box: no padding box, nothing to clip to or fill.
    val covered = BoxGeometry(10.0, 10.0, listOf(5.0, 5.0, 5.0, 5.0))
    that(BoxPaths.innerShape(covered, continuous = false).isEmpty)
    that(!BoxPaths.outerShape(covered, continuous = false).isEmpty)
  }

  @Test
  fun theRoundedRectIsTheRegionOfThePath() = expecting {
    // The shape handed to the platform and the path the painter drew before cover the same pixels: the rounded
    // rectangle's corners are quarter ellipses, the path's one cubic each (within a hundredth of a radius).
    val radii = listOf(CornerRadius(40.0, 20.0), CornerRadius(16.0), CornerRadius.ZERO, CornerRadius(30.0, 30.0))
    val g = BoxGeometry(120.0, 80.0, radii = radii)
    val shape = BoxPaths.outerShape(g, continuous = false) as? BoxShape.RoundRect
    val path = BoxPaths.outer(g, continuous = false)
    that(shape != null)
    if (shape != null) {
      var differ = 0
      for (y in 0 until 80) for (x in 0 until 120) if (inRoundRect(shape, x + 0.5, y + 0.5) != contains(path, x + 0.5, y + 0.5)) differ++
      that(differ == 0) { "$differ of 9600 points are inside one and outside the other" }
    }
  }

  @Test
  fun aSquircleCornerStartsFartherOutThanARoundOne() = expecting {
    val round = BoxPaths.rect(0.0, 0.0, 200.0, 200.0, List(4) { CornerRadius(30.0) }, false)
    val squircle = BoxPaths.rect(0.0, 0.0, 200.0, 200.0, List(4) { CornerRadius(30.0) }, true)
    // The continuous corner leaves the top edge 1.529 radii from the corner, the round one at one radius.
    val squircleStart = (squircle.ops[0] as PathOp.Move).p
    val roundStart = (round.ops[0] as PathOp.Move).p
    that(abs(squircleStart.x - 30 * 1.52866483) < 1e-6 && squircleStart.y == 0.0 && roundStart.x == 30.0) { "$squircleStart $roundStart" }
    that(contains(squircle, 100.0, 0.5) && !contains(squircle, 2.0, 2.0))
  }
}

class BorderPiecesTests {
  /** `dashed`: each side a stroke of its centerline, dashes three widths long, the gaps fitted so a dash is at both ends. */
  @Test
  fun dashedSidesAreStrokesWithFittedDashes() = expecting {
    val g = BoxGeometry(120.0, 60.0, List(4) { 3.0 })
    val dashed = CssLineStyle.DASHED.code
    val pieces = BorderPieces.border(g, IntArray(4) { dashed }, IntArray(4) { 0xFF808080.toInt() }, false)
    that(pieces.size == 4) { "${pieces.size} pieces" }
    val stroke = pieces[0].paint as? PiecePaint.Stroke
    that(stroke != null && stroke.width == 3.0 && !stroke.round)
    that(stroke?.dash?.get(0) == 9.0) { "dash ${stroke?.dash?.toList()}" }
    val length = pieces[0].path.length()
    that(abs(length - 117) < 0.01) { "length $length" }
  }

  @Test
  fun solidSidesAreGroupedByColor() = expecting {
    val g = BoxGeometry(100.0, 50.0, List(4) { 2.0 })
    val red = 0xFFFF0000.toInt()
    val blue = 0xFF0000FF.toInt()
    val four = BorderPieces.border(g, IntArray(4), IntArray(4) { red }, false)
    that(four.size == 1 && four[0].path.elements == BoxPaths.ring(g, false).elements) { "one ring" }
    val two = BorderPieces.border(g, IntArray(4), intArrayOf(red, blue, red, blue), false)
    that(two.size == 2 && two[0].color == red && two[1].color == blue)
    // A bottom border only: one piece of one side.
    val bottom = BorderPieces.border(BoxGeometry(100.0, 50.0, listOf(0.0, 0.0, 4.0, 0.0)), IntArray(4), IntArray(4) { red }, false)
    that(bottom.size == 1 && filled(bottom[0].path)(50, 47) && !filled(bottom[0].path)(50, 2))
  }

  @Test
  fun doubleIsTwoThirdsBelowThreePointsSolid() = expecting {
    val double = CssLineStyle.DOUBLE.code
    val thick = BorderPieces.pieces(BoxGeometry(100.0, 50.0, List(4) { 9.0 }), IntArray(4) { double }, IntArray(4), listOf(BoxGeometry.Side.TOP), false)
    that(thick.size == 2)
    val top = filled(thick[0].path)
    val second = filled(thick[1].path)
    that(top(50, 1) && !top(50, 4) && !second(50, 4) && second(50, 7))
    val thin = BorderPieces.pieces(BoxGeometry(100.0, 50.0, List(4) { 2.0 }), IntArray(4) { double }, IntArray(4), listOf(BoxGeometry.Side.TOP), false)
    that(thin.size == 1)
  }

  @Test
  fun dotsAreZeroDashesWithRoundCaps() = expecting {
    val p = BorderPieces.dotPattern(100.0, 4.0)
    that(p != null && p[0] == 0.0 && abs(p[1] - 100.0 / 13) < 1e-9) { "${p?.toList()}" }
    that(BorderPieces.dashPattern(10.0, 4.0) == null) { "too short for two dashes" }
  }

  @Test
  fun shadingFollowsChromium() = expecting {
    val black = 0xFF000000.toInt()
    val gray = 0xFF545454.toInt()
    // `outset` lightens the top: black becomes 0x545454; `inset` darkens it: black stays.
    that(Shading.color(black, BoxGeometry.Side.TOP, inset = false) == gray)
    that(Shading.color(black, BoxGeometry.Side.TOP, inset = true) == black)
    // `inset` lightens the bottom of a mid gray.
    val mid = 0xFF808080.toInt()
    val lighter = Shading.color(mid, BoxGeometry.Side.BOTTOM, inset = true)
    that(((lighter shr 16) and 0xFF) > 0x80)
    val darker = Shading.color(mid, BoxGeometry.Side.LEFT, inset = true)
    that(((darker shr 16) and 0xFF) < 0x80 && (darker ushr 24) == 0xFF)
  }

  @Test
  fun anOutlineGrowsOutsideTheBorderBox() = expecting {
    val g = BoxGeometry(100.0, 50.0, radii = listOf(CornerRadius(10.0), CornerRadius.ZERO, CornerRadius(10.0), CornerRadius.ZERO))
    val (origin, og) = OutlinePieces.geometry(g, 2.0, 3.0)!!
    that(origin == PathPoint(-5.0, -5.0) && og.width == 110.0 && og.height == 60.0)
    that(og.radii[0] == CornerRadius(15.0) && og.radii[1] == CornerRadius.ZERO) { "${og.radii}" }
    val ring = filled(OutlinePieces.pieces(g, 2.0, 3.0, CssLineStyle.SOLID.code, 0, false)[0].path)
    that(ring(-4, 25) && !ring(-2, 25) && !ring(50, 25))
    that(OutlinePieces.geometry(g, 0.0, 3.0) == null)
  }
}

class ShadowPathsTests {
  @Test
  fun anOuterShadowIsTheBoxGrownAndMoved() = expecting {
    val g = BoxGeometry(100.0, 50.0, radii = List(4) { CornerRadius(10.0) })
    val p = ShadowPaths.path(g, Shadow(4f, 6f, 0f, 2f, false, StyleValue.Null), false)
    that(contains(p, 103.0, 30.0) && !contains(p, 107.0, 30.0) && contains(p, 50.0, 57.0) && !contains(p, 50.0, 3.0))
  }

  @Test
  fun anInsetShadowIsAFrameAroundItsHole() = expecting {
    val g = BoxGeometry(100.0, 50.0, listOf(5.0, 5.0, 5.0, 5.0))
    val p = ShadowPaths.path(g, Shadow(0f, 0f, 4f, 3f, true, StyleValue.Null), false)
    // The hole: the padding box (5…95) shrunk by the spread (8…92).
    that(!contains(p, 50.0, 25.0) && contains(p, 6.0, 25.0) && contains(p, -10.0, 25.0))
  }
}

class BackgroundsTests {
  private val red = srgb(255, 0, 0)
  private val blue = srgb(0, 0, 255)

  @Test
  fun opaqueSRGBStopsAreNotDensified() = expecting {
    val stops = listOf(GradientRamp.Stop(0.0, red), GradientRamp.Stop(1.0, blue))
    that(GradientRamp.densified(stops, ColorSpaceCode.SRGB, HueMethod.SHORTER).size == 2)
    val oklab = GradientRamp.densified(stops, ColorSpaceCode.OKLAB, HueMethod.SHORTER)
    that(oklab.size == GradientRamp.SEGMENTS + 1)
    val mid = oklab.colors[GradientRamp.SEGMENTS / 2]
    val r = ((mid shr 16) and 0xFF) / 255.0
    val gg = ((mid shr 8) and 0xFF) / 255.0
    val b = (mid and 0xFF) / 255.0
    that(abs(r - 0.55) < 0.01 && abs(gg - 0.326) < 0.01 && abs(b - 0.637) < 0.01) { "oklab's purple: $r $gg $b" }
  }

  @Test
  fun gradientGeometryAsTheShadersTakeIt() = expecting {
    val tile = Frame(0f, 0f, 200f, 100f)
    val stops = listOf(GradientRamp.Stop(0.0, red), GradientRamp.Stop(1.5, blue))
    val linear = GradientPlan.make(Layer(LayerImage.Linear(0f, 50f, 100f, 50f), tile = tile), stops, 200.0, 100.0) as? GradientPlan.Linear
    that(linear != null && linear.x0 == 0.0 && linear.y0 == 50.0 && linear.x1 == 150.0 && linear.y1 == 50.0)
    that(linear != null && linear.positions.toList() == listOf(0f, 1f))
    val stops1 = listOf(GradientRamp.Stop(0.0, red), GradientRamp.Stop(1.0, blue))
    val radial = GradientPlan.make(Layer(LayerImage.Radial(100f, 50f, 100f, 50f), tile = tile), stops1, 200.0, 100.0) as? GradientPlan.Radial
    that(radial != null && radial.cx == 100.0 && radial.cy == 50.0 && radial.rx == 100.0 && radial.ry == 50.0)
    val conic = GradientPlan.make(Layer(LayerImage.Conic(100f, 50f, 90f), tile = tile), stops1, 200.0, 100.0) as? GradientPlan.Conic
    that(conic != null && conic.fromDegrees == 90.0 && conic.positions.first() == 0f && conic.positions.last() == 1f)
    // A repeating gradient of no length is the stops' average.
    val flat = GradientPlan.make(
      Layer(LayerImage.Linear(0f, 0f, 100f, 0f), repeating = true, tile = tile),
      listOf(GradientRamp.Stop(0.5, red), GradientRamp.Stop(0.5, blue)), 200.0, 100.0,
    )
    that(flat is GradientPlan.Solid && flat.color == 0xFF800080.toInt()) { "$flat" }
  }

  @Test
  fun aRepeatingLinearGradientIsOnePeriodTheShaderRepeats() = expecting {
    // Four periods over the tile: the shader holds one, 0…25 along the line, and repeats it.
    val tile = Frame(0f, 0f, 100f, 10f)
    val stops = listOf(GradientRamp.Stop(0.0, red), GradientRamp.Stop(0.25, blue))
    val plan = GradientPlan.make(Layer(LayerImage.Linear(0f, 0f, 100f, 0f), repeating = true, tile = tile), stops, 100.0, 10.0)
      as? GradientPlan.Linear
    that(plan != null && plan.repeat && plan.x0 == 0.0 && plan.x1 == 25.0) { "${plan?.x0} ${plan?.x1}" }
    that(plan != null && plan.colors.size == 2)
  }

  @Test
  fun aRepeatingRadialGradientIsOnePeriodFromTheCenter() = expecting {
    // A period of 0.2 of the ray starting at 0.1: the shader's ramp is the period from the center out (0…0.2), its
    // radius 0.2 of the ray's.
    val tile = Frame(0f, 0f, 200f, 100f)
    val stops = listOf(GradientRamp.Stop(0.1, red), GradientRamp.Stop(0.2, red), GradientRamp.Stop(0.2, blue), GradientRamp.Stop(0.3, blue))
    val plan = GradientPlan.make(Layer(LayerImage.Radial(100f, 50f, 100f, 50f), repeating = true, tile = tile), stops, 200.0, 100.0)
      as? GradientPlan.Radial
    that(plan != null && plan.repeat && abs(plan.rx - 20.0) < 1e-9 && abs(plan.ry - 10.0) < 1e-9) { "${plan?.rx} ${plan?.ry}" }
    // From the center: blue to 0.1 of the ray (the period from −0.1), red to 0.2, where the next period starts.
    val r = GradientRamp.argb(red)
    val b = GradientRamp.argb(blue)
    that(plan != null && plan.colors.toList() == listOf(r, b, b, r, r)) { "${plan?.colors?.map { Integer.toHexString(it) }}" }
    val expected = listOf(0f, 0f, 0.5f, 0.5f, 1f)
    that(plan != null && plan.positions.size == expected.size && plan.positions.toList().zip(expected).all { (a, e) -> abs(a - e) < 1e-6f }) {
      "${plan?.positions?.toList()}"
    }
  }

  @Test
  fun aRepeatingConicGradientIsWedgesOfEveryPeriod() = expecting {
    // 120 periods of a quarter red, the rest blue: every period's edges, around the whole turn.
    val tile = Frame(0f, 0f, 200f, 200f)
    val p = 1.0 / 120
    val stops = listOf(GradientRamp.Stop(0.0, red), GradientRamp.Stop(p / 4, red), GradientRamp.Stop(p / 4, blue), GradientRamp.Stop(p, blue))
    val plan = GradientPlan.make(Layer(LayerImage.Conic(100f, 100f, 0f), repeating = true, tile = tile), stops, 200.0, 200.0)
      as? GradientPlan.Wedges
    that(plan != null && plan.ramp.positions.first() == 0.0 && abs(plan.ramp.positions.last() - 1.0) < 1e-9)
    val reds = plan?.ramp?.let { r -> (1 until r.size).count { r.colors[it - 1] == GradientRamp.argb(red) && r.colors[it] == GradientRamp.argb(red) } }
    that(reds == 120) { "$reds red runs" }
  }

  /** A repeating conic gradient of `bands` pairs of red and blue bands, interpolated in `space`. */
  private fun bands(bands: Int, space: ColorSpaceCode): GradientPlan.Wedges? {
    val p = 1.0 / bands
    val stops = listOf(GradientRamp.Stop(0.0, red), GradientRamp.Stop(p / 2, red), GradientRamp.Stop(p / 2, blue), GradientRamp.Stop(p, blue))
    val tile = Frame(0f, 0f, 200f, 200f)
    return GradientPlan.make(Layer(LayerImage.Conic(100f, 100f, 0f), repeating = true, tile = tile, space = space.code), stops, 200.0, 200.0)
      as? GradientPlan.Wedges
  }

  @Test
  fun aBandOfOneColorIsOneWedgeInAnyColorSpace() = expecting {
    // 360 red and 360 blue bands. In sRGB the ramp has a segment per band; in Oklab every segment is cut in
    // `GradientRamp.SEGMENTS` pieces of the same color, which are still one band to fill.
    for (space in listOf(ColorSpaceCode.SRGB, ColorSpaceCode.OKLAB, ColorSpaceCode.OKLCH)) {
      val runs = bands(360, space)?.runs()
      that(runs != null && runs.size == 720) { "$space: ${runs?.size} runs for 720 bands" }
      that(runs != null && runs.zipWithNext().all { (a, b) -> a.color != b.color }) { "$space: two runs of one color side by side" }
    }
  }

  @Test
  fun theRunsOfWedgesCoverTheTurnInOrder() = expecting {
    for (space in listOf(ColorSpaceCode.SRGB, ColorSpaceCode.OKLAB)) {
      val runs = bands(90, space)?.runs() ?: emptyList()
      that(runs.isNotEmpty() && abs(runs.first().from) < 1e-9 && abs(runs.last().to - 1.0) < 1e-9) { "$space: ${runs.firstOrNull()} … ${runs.lastOrNull()}" }
      that(runs.zipWithNext().all { (a, b) -> abs(a.to - b.from) < 1e-9 }) { "$space: a gap or an overlap between two runs" }
      that(runs.all { it.to > it.from }) { "$space: an empty run" }
      // The bands are where the stops put them: red over the first half of each period.
      val period = 1.0 / 90
      that(runs.all { run -> ((run.from + run.to) / 2 % period < period / 2) == (run.color == GradientRamp.argb(red)) }) { "$space: a band of the wrong color" }
    }
  }

  @Test
  fun aColorChangeIsStepsOfHalfADegreeAndOneWedgePerColor() = expecting {
    val tile = Frame(0f, 0f, 200f, 200f)
    fun runs(a: ColorInSpace, b: ColorInSpace) =
      (GradientPlan.make(
        Layer(LayerImage.Conic(100f, 100f, 0f), repeating = true, tile = tile),
        listOf(GradientRamp.Stop(0.0, a), GradientRamp.Stop(0.25, b)), 200.0, 200.0,
      ) as? GradientPlan.Wedges)?.runs()
    // Red to blue over a quarter turn, four times: 180 steps of half a degree a period, every one another color.
    val far = runs(red, blue)
    that(far != null && far.size == 720) { "${far?.size} runs" }
    that(far != null && far.take(180).map { it.color }.distinct().size == 180)
    // Two levels of one channel over a quarter turn: three colors a period (the steps' middles round to 100, 101, 102).
    val near = runs(srgb(100, 100, 100), srgb(102, 100, 100))
    that(near != null && near.size == 12) { "${near?.size} runs for 3 colors in each of 4 periods" }
    that(near != null && near.take(3).map { (it.color shr 16) and 0xFF } == listOf(100, 101, 102)) { "${near?.take(3)}" }
  }

  @Test
  fun tilesStartWhereTheyCoverTheArea() {
    // A 30-wide tile at 10, no spacing, over 0…100: instances from -1 (−20…10) to 3 (100…130 is out).
    assertEquals(TileRun(-1, 4), TileRun.instances(10.0, 30.0, 0.0, 0.0, 100.0, repeats = true))
    assertEquals(TileRun(0, 1), TileRun.instances(10.0, 30.0, 0.0, 0.0, 100.0, repeats = false))
    val (runs, cut) = TileRun.both(TileRun(0, 200), TileRun(0, 200))
    assertTrue(cut && runs.first.count * runs.second.count <= TileRun.TILE_LIMIT)
  }

  @Test
  fun layerBoxesFollowTheBorder() = expecting {
    val g = BoxGeometry(100.0, 50.0, listOf(2.0, 4.0, 6.0, 8.0), List(4) { CornerRadius(10.0) })
    val boxes = LayerBoxes(g, List(4) { 0.0 }, false)
    val (padding, radii) = boxes.box(CssLayerClip.PADDING_BOX.code)
    that(padding == Rect(8.0, 2.0, 88.0, 42.0) && radii[0] == CornerRadius(2.0, 8.0)) { "$padding $radii" }
    val (border, _) = boxes.box(CssLayerClip.BORDER_BOX.code)
    that(border == Rect(0.0, 0.0, 100.0, 50.0))
  }
}
