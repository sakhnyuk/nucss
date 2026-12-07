// The nine-slice plan of a blurred outer `box-shadow` (BoxDrawing.kt's ShadowDraw): the shadow's
// shape and its blur are rasterized once into an alpha bitmap of the shape's corners and the
// margins of its straight edges; the middle of each edge and the interior are one pixel of the
// bitmap, stretched when drawn. A box that changes size keeps its corners and its mask, so a shadow
// whose box animates its size rasterizes once.
//
// The plan follows NitroUI 0.4.0's ShadowMask (internal there; this is nucss's own): a side's slice
// is its corner, the blur's reach and two pixels of the straight edge; the middle is one pixel. A
// shape whose straight edge is too short for two cuts (a tiny box, corners larger than the side) is
// one bitmap of the whole effect bounds. Continuous corners (`corner-shape: squircle`) are not
// sliced: their curve depends on the box's size, so the squeezed shape would have different corners.

package com.margelo.nitro.css.paint

import kotlin.math.ceil
import kotlin.math.max

/** The mask cache's byte budget, ALPHA_8 (one byte a pixel). */
internal const val SHADOW_MASK_BYTES = 2 * 1024 * 1024

/** An outer shadow's shape in pixels: the box grown by the spread and moved by the offset, radii grown too. */
internal class ShadowShape(
  val left: Float,
  val top: Float,
  val right: Float,
  val bottom: Float,
  /** Top-left, top-right, bottom-right, bottom-left, in pixels. */
  val radii: List<CornerRadius>,
  /** `corner-shape: squircle`. */
  val continuous: Boolean,
)

/**
 * Where a shadow's mask goes: the bitmap's size, the source and destination cuts on each axis, and
 * the squeezed shape to rasterize in the bitmap. The destination cuts are relative to the effect
 * bounds' top-left corner.
 */
internal class ShadowSlices private constructor(
  val sourceWidth: Int,
  val sourceHeight: Int,
  val sourceX: IntArray,
  val destX: IntArray,
  val sourceY: IntArray,
  val destY: IntArray,
  /** The shape in the bitmap's pixels; its straight edges are two blur margins and one pixel. */
  val shape: ShadowShape,
) {
  /** ALPHA_8: one byte a pixel. A Long: a very large blur can exceed an Int before the budget rejects it. */
  val bytes: Long get() = sourceWidth.toLong() * sourceHeight.toLong()

  /**
   * The cache's key: the same bitmap serves every box with this shape's corners, blur and sub-pixel
   * offset, whatever its size.
   */
  fun key(blur: Float): ShadowMaskKey = ShadowMaskKey(
    sourceWidth,
    sourceHeight,
    shape.left,
    shape.top,
    shape.right,
    shape.bottom,
    shape.radii.flatMap { listOf(it.x.toFloat(), it.y.toFloat()) },
    blur,
  )

  companion object {
    /**
     * The plan for [shape], whose blurred effect bounds are `[pixelLeft, pixelTop, pixelRight,
     * pixelBottom]`; [margin] is the blur's reach plus two pixels. `null` for continuous corners and
     * for an empty bitmap.
     */
    fun of(
      shape: ShadowShape,
      pixelLeft: Int,
      pixelTop: Int,
      pixelRight: Int,
      pixelBottom: Int,
      margin: Int,
    ): ShadowSlices? {
      if (shape.continuous) return null
      val width = pixelRight - pixelLeft
      val height = pixelBottom - pixelTop
      if (width <= 0 || height <= 0) return null
      val r = shape.radii
      val leftRadius = max(r[0].x, r[3].x)
      val rightRadius = max(r[1].x, r[2].x)
      val topRadius = max(r[0].y, r[1].y)
      val bottomRadius = max(r[2].y, r[3].y)
      val left = ceil(shape.left - pixelLeft + leftRadius).toInt() + margin
      val right = ceil(pixelRight - shape.right + rightRadius).toInt() + margin
      val top = ceil(shape.top - pixelTop + topRadius).toInt() + margin
      val bottom = ceil(pixelBottom - shape.bottom + bottomRadius).toInt() + margin
      val xs = cuts(width, left, right)
      val ys = cuts(height, top, bottom)
      val sourceWidth = xs.first.last()
      val sourceHeight = ys.first.last()
      if (sourceWidth <= 0 || sourceHeight <= 0) return null
      val removedWidth = width - sourceWidth
      val removedHeight = height - sourceHeight
      val squeezed = ShadowShape(
        shape.left - pixelLeft,
        shape.top - pixelTop,
        shape.right - pixelLeft - removedWidth,
        shape.bottom - pixelTop - removedHeight,
        shape.radii,
        false,
      )
      return ShadowSlices(sourceWidth, sourceHeight, xs.first, xs.second, ys.first, ys.second, squeezed)
    }

    private fun cuts(size: Int, leading: Int, trailing: Int): Pair<IntArray, IntArray> {
      val stretch = size - leading - trailing
      if (stretch <= 1) {
        val edges = intArrayOf(0, size)
        return edges to edges
      }
      val source = intArrayOf(0, leading, leading + 1, leading + 1 + trailing)
      val dest = intArrayOf(0, leading, size - trailing, size)
      return source to dest
    }
  }
}

/** A mask's identity in the cache: the squeezed shape, its radii, and the blur's radius in pixels. */
internal data class ShadowMaskKey(
  val sourceWidth: Int,
  val sourceHeight: Int,
  val left: Float,
  val top: Float,
  val right: Float,
  val bottom: Float,
  /** Top-left x and y, top-right, bottom-right, bottom-left. */
  val radii: List<Float>,
  val blur: Float,
)
