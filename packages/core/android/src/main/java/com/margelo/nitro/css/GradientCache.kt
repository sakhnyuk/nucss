// Process-wide display-scaled LRU cache (8–24 MB, ARGB_8888; max single entry <= budget / 4) for rasterized
// repeating-conic tiles (API 26–32, software canvases, or periods exceeding MAX_AGSL_STOPS) and composite
// multi-layer / blended background stacks (BoxDrawing.kt, BoxDrawable.kt). UI thread only.

package com.margelo.nitro.css

import android.content.res.Resources
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.util.LruCache
import com.margelo.nitro.css.paint.BackgroundLayerKey
import com.margelo.nitro.css.paint.GradientPlan
import com.margelo.nitro.css.paint.GradientTileKey
import com.margelo.nitro.css.paint.gradientCacheBudget
import com.margelo.nitro.css.paint.gradientCacheMaxEntryBytes
import kotlin.math.ceil

internal object GradientCache {
  val budgetBytes: Int = run {
    val dm = Resources.getSystem().displayMetrics
    gradientCacheBudget(dm.widthPixels, dm.heightPixels)
  }

  val maxEntryBytes: Int = gradientCacheMaxEntryBytes(budgetBytes)

  private val entries = object : LruCache<Any, Bitmap>(budgetBytes) {
    override fun sizeOf(key: Any, value: Bitmap): Int = value.allocationByteCount
  }

  /**
   * Returns a cached ARGB_8888 bitmap for a repeating-conic tile, rasterizing its wedges once on a miss.
   * Returns `null` when the tile exceeds [maxEntryBytes] or has no period descriptor (caller draws wedges directly).
   */
  fun getConic(plan: GradientPlan.Wedges, scale: Float, tileWidth: Float, tileHeight: Float): Bitmap? {
    val period = plan.period ?: return null
    val w = ceil(tileWidth).toInt()
    val h = ceil(tileHeight).toInt()
    if (w <= 0 || h <= 0) return null
    val key = GradientTileKey.ofConic(w, h, scale, plan.cx, plan.cy, plan.fromDegrees, period)
    if (!key.fitsBudget(budgetBytes)) return null
    entries.get(key)?.let { return it }
    val bitmap = rasterWedges(plan, scale, w, h)
    if (bitmap.allocationByteCount <= maxEntryBytes) entries.put(key, bitmap)
    return bitmap
  }

  /** Returns an already-cached composite background bitmap without allocating, or `null` on a miss. */
  fun getBackgroundIfPresent(key: BackgroundLayerKey): Bitmap? = entries.get(key)

  /**
   * Returns a cached ARGB_8888 bitmap of a composite background stack (`background-color` + `layers` + `blends`),
   * rasterizing once on a miss. Returns `null` if the box exceeds [maxEntryBytes].
   */
  fun getBackground(key: BackgroundLayerKey, render: (Canvas) -> Unit): Bitmap? {
    if (!key.fitsBudget(budgetBytes)) return null
    entries.get(key)?.let { return it }
    val bitmap = Bitmap.createBitmap(key.widthPx, key.heightPx, Bitmap.Config.ARGB_8888)
    bitmap.density = Bitmap.DENSITY_NONE
    render(Canvas(bitmap))
    if (bitmap.allocationByteCount <= maxEntryBytes) entries.put(key, bitmap)
    return bitmap
  }

  /** Drops every cached tile and composite background (memory trim or tests). */
  fun clear() = entries.evictAll()

  private fun rasterWedges(
    plan: GradientPlan.Wedges,
    scale: Float,
    w: Int,
    h: Int,
  ): Bitmap {
    val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    bitmap.density = Bitmap.DENSITY_NONE
    val canvas = Canvas(bitmap)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG).also { it.style = Paint.Style.FILL }
    // Rasterize across the full integer `ceil(tileWidth) × ceil(tileHeight)` bitmap so fractional tile sizes
    // sharing `(w, h)` (e.g. 100.2 and 100.7) never leave an unpainted rightmost/bottommost pixel column.
    for ((path, color) in LayerDraw.wedgesOf(plan, scale, w.toFloat(), h.toFloat())) {
      paint.color = color
      canvas.drawPath(path, paint)
    }
    return bitmap
  }
}
