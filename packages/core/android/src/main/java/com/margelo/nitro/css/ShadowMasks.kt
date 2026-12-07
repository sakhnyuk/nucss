// The cache of blurred `box-shadow` masks (BoxDrawing.kt's ShadowDraw): the alpha of a shadow's
// shape, blurred once, as a nine-slice bitmap drawn in the shadow's color. The shape, the blur and
// the cache key are platform-independent (paint/ShadowSlices.kt); this file is the bitmap, the blur
// and the LRU.
//
// One process-wide cache: masks are keyed by shape, not by view, so every card of a list with the
// same corners and blur shares one bitmap. Its byte budget bounds the bitmaps kept; a mask larger
// than the budget is drawn but not kept. UI thread only (the painter records display lists there).

package com.margelo.nitro.css

import android.graphics.Bitmap
import android.graphics.BlurMaskFilter
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.util.LruCache
import com.margelo.nitro.css.paint.BoxPaths
import com.margelo.nitro.css.paint.SHADOW_MASK_BYTES
import com.margelo.nitro.css.paint.ShadowMaskKey
import com.margelo.nitro.css.paint.ShadowSlices

/** A nine-slice mask: an ALPHA_8 bitmap of one shadow shape, drawn in a color. */
internal class ShadowMask(private val bitmap: Bitmap, private val slices: ShadowSlices) {
  private val src = Rect()
  private val dst = Rect()

  /** Draws the mask at the effect bounds' top-left corner `(left, top)`, in `paint`'s color. */
  fun draw(canvas: Canvas, left: Int, top: Int, paint: Paint) {
    val sx = slices.sourceX
    val sy = slices.sourceY
    val dx = slices.destX
    val dy = slices.destY
    for (row in 0 until sy.lastIndex) {
      for (column in 0 until sx.lastIndex) {
        src.set(sx[column], sy[row], sx[column + 1], sy[row + 1])
        dst.set(left + dx[column], top + dy[row], left + dx[column + 1], top + dy[row + 1])
        canvas.drawBitmap(bitmap, src, dst, paint)
      }
    }
  }
}

/** The masks kept: an LRU of [SHADOW_MASK_BYTES] of ALPHA_8 bitmaps. */
internal object ShadowMaskCache {
  private val masks = object : LruCache<ShadowMaskKey, Bitmap>(SHADOW_MASK_BYTES) {
    override fun sizeOf(key: ShadowMaskKey, value: Bitmap): Int = value.allocationByteCount
  }

  /** The mask for `key`; made from `slices` at the first use. UI thread only. */
  fun get(key: ShadowMaskKey, slices: ShadowSlices): Bitmap {
    masks.get(key)?.let { return it }
    val bitmap = raster(key.blur, slices)
    if (bitmap.allocationByteCount <= SHADOW_MASK_BYTES) masks.put(key, bitmap)
    return bitmap
  }

  /** Drops every mask (a memory trim; tests). */
  fun clear() = masks.evictAll()

  private fun raster(blur: Float, slices: ShadowSlices): Bitmap {
    val bitmap = Bitmap.createBitmap(slices.sourceWidth, slices.sourceHeight, Bitmap.Config.ALPHA_8)
    bitmap.density = Bitmap.DENSITY_NONE
    val canvas = Canvas(bitmap)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    paint.color = Color.BLACK
    if (blur > 0f) paint.maskFilter = BlurMaskFilter(blur, BlurMaskFilter.Blur.NORMAL)
    val s = slices.shape
    val path = BoxPaths.rect(
      s.left.toDouble(),
      s.top.toDouble(),
      (s.right - s.left).toDouble(),
      (s.bottom - s.top).toDouble(),
      s.radii,
      false,
    )
    canvas.drawPath(AndroidPathSink.path(path, 1f), paint)
    return bitmap
  }
}
