// Process-wide LRU cache (MASK_BITMAP_BYTES = 4 MB, ALPHA_8) for rasterized `mask-image` layers
// (MaskDrawable.kt, DropShadowDrawer.kt). Each mask stack is rasterized once into a temporary ARGB_8888
// bitmap (preserving exact `mask-composite` and `mask-mode: luminance` semantics across API 26–36),
// extracted to an ALPHA_8 bitmap (1 byte/pixel), and shared across views with the same [MaskBitmapKey].
// Masks backed by `Bitmap.Config.HARDWARE` drawables, masks waiting on an async image, or masks exceeding the
// budget are marked uncacheable (`MaskBitmapKey.cacheable == false`) so callers fall back to direct `saveLayer`
// on the hardware canvas without risking a software-Canvas crash. UI thread only.

package com.margelo.nitro.css

import android.graphics.Bitmap
import android.graphics.Canvas
import android.util.LruCache
import com.margelo.nitro.css.paint.MASK_BITMAP_BYTES
import com.margelo.nitro.css.paint.MaskBitmapKey

internal object MaskBitmapCache {
  private val masks = object : LruCache<MaskBitmapKey, Bitmap>(MASK_BITMAP_BYTES) {
    override fun sizeOf(key: MaskBitmapKey, value: Bitmap): Int = value.allocationByteCount
  }

  /** Returns an already-cached ALPHA_8 mask bitmap without allocating, or `null` on a miss. */
  fun getIfPresent(key: MaskBitmapKey): Bitmap? = masks.get(key)

  /**
   * Returns the cached ALPHA_8 mask for [key], rasterizing all mask layers once on a miss.
   * Returns `null` when [key] is not cacheable (exceeds [MASK_BITMAP_BYTES], uses a `Bitmap.Config.HARDWARE`
   * bitmap, or has a pending async image).
   */
  fun get(key: MaskBitmapKey, renderLayers: (Canvas) -> Unit): Bitmap? {
    if (!key.cacheable) return null
    masks.get(key)?.let { return it }
    val temp = Bitmap.createBitmap(key.widthPx, key.heightPx, Bitmap.Config.ARGB_8888)
    renderLayers(Canvas(temp))
    val alpha = temp.extractAlpha()
    alpha.density = Bitmap.DENSITY_NONE
    temp.recycle()
    if (alpha.allocationByteCount <= MASK_BITMAP_BYTES) masks.put(key, alpha)
    return alpha
  }

  /** Drops every cached mask (memory trim or tests). */
  fun clear() = masks.evictAll()
}
