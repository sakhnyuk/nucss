// `mask-image` on Android: the view's foreground, drawn after its content and its children (and over the outline,
// which the mask covers too), composites the mask's layers into the view with `DST_IN`: what the mask doesn't cover
// is cleared. That only touches the view's own pixels when the view draws into a layer of its own, so a masked view
// gets a hardware layer (BoxStyle.kt). It works on any view: our `View`, NitroUI's label and image.
//
// All mask layers (`LayerDraw`: gradients and images, tiles, clips, `mask-composite`, `mask-mode: luminance`) are
// rasterized once into a shared ALPHA_8 bitmap (`MaskBitmapCache`, 4 MB LRU) and composited in one `drawBitmap` call
// with `DST_IN`, eliminating per-frame offscreen `saveLayer` passes while content inside the view animates. Masks
// larger than the cache budget or waiting on an async image fall back to direct `saveLayer` drawing.

package com.margelo.nitro.css

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.PixelFormat
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.drawable.Drawable
import android.graphics.drawable.DrawableWrapper
import android.os.SystemClock
import android.view.View
import com.margelo.nitro.css.paint.BoxGeometry
import com.margelo.nitro.css.paint.CacheStabilityGate
import com.margelo.nitro.css.paint.CornerRadius
import com.margelo.nitro.css.paint.CssMaskMode
import com.margelo.nitro.css.paint.GradientRamp
import com.margelo.nitro.css.paint.Layer
import com.margelo.nitro.css.paint.LayerBoxes
import com.margelo.nitro.css.paint.LayerImage
import com.margelo.nitro.css.paint.MaskBitmapKey
import com.margelo.nitro.css.paint.ResolvedStopKey

/** What the mask draws; lengths in dp. Structural equality avoids rebuilding when unrelated box styles update. */
internal class MaskSpec(
  val density: Float,
  val widths: List<Double>,
  val radii: List<CornerRadius>,
  val continuous: Boolean,
  /** `mask-image`, the first on top, and each gradient's stops resolved. */
  val layers: List<Layer>,
  val layerStops: List<List<GradientRamp.Stop>>,
  /** `CssImages.loadedGeneration(index)` for each `LayerImage.Image` layer (`-1` if not loaded yet). */
  val imageGenerations: List<Int> = emptyList(),
) {
  val stopKeys: List<List<ResolvedStopKey>> = layerStops.map { list -> list.map(ResolvedStopKey::of) }

  override fun equals(other: Any?): Boolean {
    if (this === other) return true
    if (other !is MaskSpec) return false
    return density == other.density &&
      widths == other.widths &&
      radii == other.radii &&
      continuous == other.continuous &&
      layers == other.layers &&
      stopKeys == other.stopKeys &&
      imageGenerations == other.imageGenerations
  }

  override fun hashCode(): Int {
    var r = density.hashCode()
    r = 31 * r + widths.hashCode()
    r = 31 * r + radii.hashCode()
    r = 31 * r + continuous.hashCode()
    r = 31 * r + layers.hashCode()
    r = 31 * r + stopKeys.hashCode()
    r = 31 * r + imageGenerations.hashCode()
    return r
  }
}

internal class MaskDrawable(platform: Drawable?) : DrawableWrapper(platform) {
  var spec: MaskSpec? = null
    set(value) {
      if (field == value) return
      field = value
      built = false
      cachedKey = null
      if (value == null) {
        unscheduleSelf(settle)
        maskGate.reset()
      }
      invalidateSelf()
    }

  private var built = false
  private var builtWidth = -1
  private var builtHeight = -1
  private var cachedKey: MaskBitmapKey? = null
  private val maskGate = CacheStabilityGate<MaskBitmapKey>()
  private val settle = Runnable { invalidateSelf() }
  private val layers = ArrayList<LayerDraw>()
  private val composite = Paint().also { it.xfermode = PorterDuffXfermode(PorterDuff.Mode.DST_IN) }
  private val alphaComposite = Paint().also {
    it.color = Color.BLACK
    it.xfermode = PorterDuffXfermode(PorterDuff.Mode.DST_IN)
    it.isFilterBitmap = false
  }

  /** Hooks the wrapped drawable to this one again (the view clears the callback of the foreground it replaces). */
  fun adopt() {
    val inner = drawable ?: return
    inner.callback = this
    inner.setVisible(isVisible, false)
    inner.state = state
    inner.bounds = bounds
  }

  override fun getOpacity(): Int = PixelFormat.TRANSLUCENT

  override fun getConstantState(): ConstantState? = null

  /** Returns the shared ALPHA_8 mask bitmap for `w × h` pixels, or `null` if not cacheable (for DropShadowDrawer). */
  fun cachedAlphaBitmap(w: Int, h: Int): Bitmap? {
    val s = spec ?: return null
    if (w <= 0 || h <= 0) return null
    val key = maskKey(s, w, h)
    if (!key.cacheable) return null
    return MaskBitmapCache.get(key) { c ->
      val builtLayers = buildLayers(s, w, h, callback as? View)
      for (layer in builtLayers) layer.draw(c)
    }
  }

  /** The cache key of the current mask at `w × h` pixels, or `null` when uncacheable. */
  fun cacheKey(w: Int, h: Int): MaskBitmapKey? {
    val s = spec ?: return null
    if (w <= 0 || h <= 0) return null
    return maskKey(s, w, h).takeIf { it.cacheable }
  }

  override fun draw(canvas: Canvas) {
    drawable?.draw(canvas)
    val s = spec ?: return
    val b = bounds
    val w = b.width()
    val h = b.height()
    if (w <= 0 || h <= 0) return
    // A view draws its foreground in its content's coordinates: on a view that scrolls (a scroll view) the mask is the
    // box's, at the scroll offset, as a view draws its background.
    val host = callback as? View
    val (x, y) = (b.left + (host?.scrollX ?: 0)).toFloat() to (b.top + (host?.scrollY ?: 0)).toFloat()
    val key = if (built && builtWidth == w && builtHeight == h) {
      cachedKey
    } else {
      built = true
      builtWidth = w
      builtHeight = h
      layers.clear()
      maskKey(s, w, h).also { cachedKey = it }
    }
    // Software Canvas treats ALPHA_8 drawBitmap as a coverage mask (DST_IN won't clear zero-alpha pixels), so only
    // use the cached ALPHA_8 fast path on hardware canvases (every masked view gets LAYER_TYPE_HARDWARE).
    if (key != null && key.cacheable && canvas.isHardwareAccelerated) {
      val now = SystemClock.uptimeMillis()
      val hit = MaskBitmapCache.getIfPresent(key)
      val alpha = if (hit != null) {
        maskGate.record(key, now)
        unscheduleSelf(settle)
        hit
      } else if (maskGate.record(key, now)) {
        unscheduleSelf(settle)
        MaskBitmapCache.get(key) { c ->
          val builtLayers = buildLayers(s, w, h, host)
          for (layer in builtLayers) layer.draw(c)
        }
      } else {
        unscheduleSelf(settle)
        scheduleSelf(settle, now + CacheStabilityGate.DEFAULT_STABLE_MS)
        null
      }
      if (alpha != null) {
        canvas.drawBitmap(alpha, x, y, alphaComposite)
        return
      }
    } else {
      unscheduleSelf(settle)
      maskGate.reset()
    }
    // Direct fallback (warming up, animating key, hardware bitmap, over cache budget, or image still loading).
    if (layers.isEmpty()) layers.addAll(buildLayers(s, w, h, host))
    val save = canvas.saveLayer(x, y, x + w, y + h, composite)
    canvas.translate(x, y)
    for (layer in layers) layer.draw(canvas)
    canvas.restoreToCount(save)
  }

  private fun maskKey(s: MaskSpec, w: Int, h: Int): MaskBitmapKey {
    val hasHardware = s.layers.any { layer ->
      val img = layer.image as? LayerImage.Image ?: return@any false
      layer.mode != CssMaskMode.LUMINANCE.code && CssImages.isHardwareBacked(img.index.toInt())
    }
    return MaskBitmapKey.of(w, h, s.density, s.widths, s.radii, s.continuous, s.layers, s.layerStops, s.imageGenerations, hasHardware)
  }

  private fun buildLayers(s: MaskSpec, w: Int, h: Int, host: View?): List<LayerDraw> {
    val d = s.density
    val g = BoxGeometry(w / d.toDouble(), h / d.toDouble(), s.widths, s.radii)
    // A mask's boxes start at the border box (CSS Masking 1): the engine's tiles say so.
    return LayerDraw.build(s.layers, s.layerStops, LayerBoxes(g, List(4) { 0.0 }, s.continuous), d, host, mask = true)
  }
}
