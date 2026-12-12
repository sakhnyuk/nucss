// The box of a view as one `Drawable`, the view's background: the Android form of what
// ios/Paint/BoxStyle.swift's `BoxPainter`, Shadows.swift's `ShadowPainter` and Backgrounds.swift's
// `LayersPainter` put in the view's layer as sublayers. Bottom to top (docs/internals/ANDROID.md "The painter"):
// the outer shadows, the view's own background drawable (NitroUI's, which it keeps mutating from its
// props), the CSS background color and the background layers, the border, the inset shadows. The
// outline is the view's foreground (OutlineDrawable.kt), above the children.
//
// The view's own background is wrapped (`DrawableWrapper`): it keeps being drawn, its invalidations
// reach the view through this drawable, it keeps the view's bounds, state, visibility and outline
// (NitroUI's corner radius and `clipToOutline` read the outline). Where NitroUI doesn't round it —
// radii that differ, elliptical ones, `corner-shape: squircle` — it is clipped to the box's outer
// edge here.
//
// Changes from the Swift:
// - Everything is drawn by this one drawable, also a box one `CALayer` could draw (the Swift keeps
//   that on the view's own layer); a uniform circular radius is also handed to NitroUI's
//   `cornerRadius` prop (BoxStyle.kt), which rounds its own background and clips the children.
// - Paths and paints are built for the box's size in pixels when the styles or the size change
//   (`build`), lazily at the next draw; drawing allocates nothing.
// - An outer shadow is drawn outside the view's bounds: View records its background in a
//   `RenderNode` that doesn't clip to the drawable's bounds, and NitroUI's containers don't clip
//   their children (`clipChildren = false`). SHORTCUT (read in the platform's and NitroUI's code,
//   not measured): a parent that clips its children (not a NitroUI container), a view whose alpha is
//   below 1 (the platform's alpha layer is the view's bounds; NitroUI's own shadows avoid it in its
//   container's `onSetAlpha`, which this package can't reach) and a view NitroUI clips to its
//   outline (`overflow` with a radius) cut the outer shadows at the view's edge.
// - `background-clip: content-box` is the padding box, as on iOS (the used padding isn't known).
// - Image layers: a drawable of the stylesheet's image (CssImages.kt) per tile; nothing until it is loaded, then
//   the box is drawn again. Dropped, as in the Swift: `background-clip: text` (reported).

package com.nucss.paint
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PixelFormat
import android.graphics.RectF
import android.graphics.Region
import android.graphics.drawable.Drawable
import android.graphics.drawable.DrawableWrapper
import android.os.Build
import android.os.SystemClock
import android.view.View
import kotlin.math.abs
import kotlin.math.max

class BoxDrawable(platform: Drawable?) : DrawableWrapper(platform) {
  /** What to draw; a new one is built at the next draw. */
  var spec: BoxSpec? = null
    set(value) {
      if (field == value) return
      field = value
      built = false
      if (value == null) {
        settle?.let(::unscheduleSelf)
        bgGate?.reset()
      }
      invalidateSelf()
    }

  private var built = false
  private var builtWidth = -1
  private var builtHeight = -1
  private var hasBox = false
  private var hasRadii = false
  private var hasInner = false
  private var outerPath: Path? = null
  private var innerPath: Path? = null
  private var innerBounds: RectF? = null
  /** In drawing order (the last shadow first). */
  private var outerShadows: ArrayList<ShadowDraw>? = null
  private var innerShadows: ArrayList<ShadowDraw>? = null
  /** In drawing order (the bottom layer first). */
  private var layers: ArrayList<LayerDraw>? = null
  private var blends = false
  private var cacheBackgroundKey: BackgroundLayerKey? = null
  private var bgGate: CacheStabilityGate<BackgroundLayerKey>? = null
  private var settle: Runnable? = null
  private var pieces: ArrayList<PieceDraw>? = null

  /**
   * Hooks the wrapped drawable to this one again: the view clears the callback of the background it
   * replaces (the drawable wrapped here) when this one is set.
   */
  fun adopt() {
    val inner = drawable ?: return
    inner.callback = this
    inner.setVisible(isVisible, false)
    inner.state = state
    inner.bounds = bounds
  }

  /** `visibility: hidden`: draws nothing, the wrapped drawable neither (Visibility.kt). */
  var concealed = false
    set(value) {
      if (field == value) return
      field = value
      invalidateSelf()
    }

  /** Whether this drawable fills its outer box with an opaque background color (for DropShadowDrawer). */
  val hasOpaqueBackground: Boolean
    get() = !concealed && spec?.let { s -> s.background != null && (s.background ushr 24) == 0xFF } == true

  /** Whether this drawable draws any outer `box-shadow` extending beyond its border box. */
  val hasOuterShadow: Boolean
    get() = spec?.shadows?.any { !it.inset } == true

  override fun getOpacity(): Int = PixelFormat.TRANSLUCENT

  override fun getConstantState(): ConstantState? = null

  override fun draw(canvas: Canvas) {
    if (concealed) return
    val s = spec
    val inner = drawable
    if (s == null) {
      inner?.draw(canvas)
      return
    }
    val b = bounds
    build(s, b.width(), b.height())
    val left = b.left.toFloat()
    val top = b.top.toFloat()
    val save = canvas.save()
    canvas.translate(left, top)
    // Outer shadows: outside the border edge only.
    val outShadows = outerShadows
    val op = outerPath
    if (hasBox && !outShadows.isNullOrEmpty() && op != null) {
      val clip = canvas.save()
      if (Build.VERSION.SDK_INT >= 26) {
        canvas.clipOutPath(op)
      } else {
        @Suppress("DEPRECATION")
        canvas.clipPath(op, Region.Op.DIFFERENCE)
      }
      for (i in 0 until outShadows.size) outShadows[i].draw(canvas)
      canvas.restoreToCount(clip)
    }
    // The view's own background, in its own bounds.
    if (inner != null) {
      val clip = canvas.save()
      if (s.clipPlatform && hasBox && hasRadii && op != null) canvas.clipPath(op)
      canvas.translate(-left, -top)
      inner.draw(canvas)
      canvas.restoreToCount(clip)
    }
    // The background color and layers, isolated while a layer blends with the ones under it.
    // Skip baking while scaled above 1x (so hard gradient stripes stay sharp under zoom) or while the key is still
    // changing (CacheStabilityGate prevents animating size/colors/stops from thrashing GradientCache).
    val bgKey = cacheBackgroundKey
    val host = callback as? View
    val zoomed = host != null && (abs(host.scaleX) > 1.01f || abs(host.scaleY) > 1.01f)
    if (bgKey != null && hasBox && !zoomed) {
      val w = b.width()
      val h = b.height()
      val now = SystemClock.uptimeMillis()
      val gate = bgGate ?: CacheStabilityGate<BackgroundLayerKey>().also { bgGate = it }
      val settleRunnable = settle ?: Runnable { invalidateSelf() }.also { settle = it }
      val hit = GradientCache.getBackgroundIfPresent(bgKey)
      val baked = if (hit != null) {
        gate.record(bgKey, now)
        unscheduleSelf(settleRunnable)
        hit
      } else if (gate.record(bgKey, now)) {
        unscheduleSelf(settleRunnable)
        GradientCache.getBackground(bgKey) { c ->
          drawBackgroundStack(c, s, w.toFloat(), h.toFloat(), skipConicTileCache = true, isolateBlend = false)
        }
      } else {
        unscheduleSelf(settleRunnable)
        scheduleSelf(settleRunnable, now + CacheStabilityGate.DEFAULT_STABLE_MS)
        null
      }
      if (baked != null) {
        canvas.drawBitmap(baked, 0f, 0f, sharedCachePaint)
      } else {
        drawBackgroundStack(canvas, s, w.toFloat(), h.toFloat(), skipConicTileCache = false, isolateBlend = true)
      }
    } else {
      settle?.let(::unscheduleSelf)
      if (bgKey == null) bgGate?.reset()
      drawBackgroundStack(canvas, s, b.width().toFloat(), b.height().toFloat(), skipConicTileCache = false, isolateBlend = true)
    }
    val pieceList = pieces
    if (pieceList != null) {
      for (i in 0 until pieceList.size) pieceList[i].draw(canvas)
    }
    // Inset shadows: inside the padding edge.
    val inShadows = innerShadows
    val ip = innerPath
    if (hasInner && !inShadows.isNullOrEmpty() && ip != null) {
      val clip = canvas.save()
      canvas.clipPath(ip)
      for (i in 0 until inShadows.size) inShadows[i].draw(canvas)
      canvas.restoreToCount(clip)
    }
    canvas.restoreToCount(save)
  }

  private fun drawBackgroundStack(
    canvas: Canvas,
    s: BoxSpec,
    width: Float,
    height: Float,
    skipConicTileCache: Boolean,
    isolateBlend: Boolean,
  ) {
    val isolated = if (isolateBlend && blends && Build.VERSION.SDK_INT >= 29) canvas.saveLayer(0f, 0f, width, height, null) else -1
    val bg = s.background
    if (bg != null && hasBox) {
      sharedBackgroundPaint.color = bg
      val op = if (hasRadii) outerPath else null
      if (op != null) canvas.drawPath(op, sharedBackgroundPaint) else canvas.drawRect(0f, 0f, width, height, sharedBackgroundPaint)
    }
    val layerList = layers
    if (layerList != null) {
      for (i in 0 until layerList.size) layerList[i].draw(canvas, skipConicTileCache = skipConicTileCache)
    }
    if (isolated >= 0) canvas.restoreToCount(isolated)
  }

  /** The paths and paints for a box `w` × `h` pixels, once per spec and size. */
  private fun build(s: BoxSpec, w: Int, h: Int) {
    if (built && w == builtWidth && h == builtHeight) return
    built = true
    builtWidth = w
    builtHeight = h
    outerShadows?.clear()
    innerShadows?.clear()
    layers?.clear()
    pieces?.clear()

    val d = s.density
    val g = BoxGeometry(w / d.toDouble(), h / d.toDouble(), s.widths, s.radii)
    val c = s.continuous
    hasBox = w > 0 && h > 0
    hasRadii = g.radii.any { !it.isZero }
    var hasOuterShadow = false
    var hasInsetShadow = false
    for (i in 0 until s.shadows.size) {
      if (s.shadows[i].inset) hasInsetShadow = true else hasOuterShadow = true
    }
    if (hasRadii || hasOuterShadow) {
      val op = outerPath ?: Path().also { outerPath = it }
      AndroidPathSink.fill(op, BoxPaths.outerShape(g, c), d)
    }
    if (hasInsetShadow) {
      val inner = BoxPaths.innerShape(g, c)
      hasInner = !inner.isEmpty
      val ip = innerPath ?: Path().also { innerPath = it }
      val ib = innerBounds ?: RectF().also { innerBounds = it }
      AndroidPathSink.fill(ip, inner, d)
      ip.computeBounds(ib, true)
    } else {
      hasInner = false
    }

    if (s.shadows.isNotEmpty()) {
      for (i in s.shadows.indices.reversed()) {
        val shadow = s.shadows[i]
        val path = AndroidPathSink.path(ShadowPaths.path(g, shadow, c), d)
        if (path.isEmpty) continue
        // CSS's blur radius is twice the deviation.
        val sigma = max(shadow.blur, 0f) * d / 2
        val draw = ShadowDraw(
          path,
          s.shadowColors[i],
          sigma,
          if (shadow.inset) innerBounds else null,
          if (shadow.inset) null else ShadowPaths.shape(g, shadow, c, d.toDouble()),
        )
        if (shadow.inset) {
          (innerShadows ?: ArrayList<ShadowDraw>().also { innerShadows = it }).add(draw)
        } else {
          (outerShadows ?: ArrayList<ShadowDraw>().also { outerShadows = it }).add(draw)
        }
      }
    }

    if (s.layers.isNotEmpty()) {
      val boxes = LayerBoxes(g, BoxGeometry.ZERO_WIDTHS, c)
      val builtLayers = LayerDraw.build(s.layers, s.layerStops, boxes, d, callback as? android.view.View, mask = false)
      val list = layers ?: ArrayList<LayerDraw>(builtLayers.size).also { layers = it }
      list.addAll(builtLayers)
      blends = list.any { it.blends }
      var totalTileCount = 0
      for (i in 0 until list.size) {
        totalTileCount += list[i].tileCount
      }
      val hasImage = s.layers.any { it.image is LayerImage.Image }
      val hasRepeating = s.layers.any { it.repeating }
      cacheBackgroundKey = if (shouldCacheBackgroundStack(
          hasBox = hasBox,
          hasImage = hasImage,
          blends = blends,
          layerCount = s.layers.size,
          hasRepeatingGradient = hasRepeating,
          totalTileCount = totalTileCount,
        )
      ) {
        BackgroundLayerKey.of(w, h, d, s.widths, s.radii, c, s.background, s.layers, s.layerStops)
          .takeIf { it.fitsBudget(GradientCache.budgetBytes) }
      } else {
        null
      }
    } else {
      blends = false
      cacheBackgroundKey = null
    }

    if (s.widths.any { it > 0.0 }) {
      val borderPieces = BorderPieces.border(g, s.borderStyles, s.borderColors, c)
      if (borderPieces.isNotEmpty()) {
        val list = pieces ?: ArrayList<PieceDraw>(borderPieces.size).also { pieces = it }
        for (piece in borderPieces) list.add(PieceDraw(piece, d))
      }
    }
  }

  private companion object {
    /** Main-thread-only shared Paint; color is set immediately before each drawPath/drawRect. */
    val sharedBackgroundPaint = Paint(Paint.ANTI_ALIAS_FLAG)
    /** Main-thread-only immutable Paint for drawing baked gradient bitmaps. */
    val sharedCachePaint = Paint(Paint.FILTER_BITMAP_FLAG)
  }
}
