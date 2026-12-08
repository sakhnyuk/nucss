// Two-level general `filter: drop-shadow()` renderer for `CssViewGroup` on Android:
//
// Level 1 (invariant analytical silhouette — 0 blurs/frame, API 26–36):
// When a shadowed `CssViewGroup` consists of opaque clipping barriers (Subcase A: itself; Subcase B: its direct
// visible children when `host` has no CSS background/border/shadow/outline/mask and an empty NitroUI platform
// `GradientDrawable`, with optional cached ALPHA_8 `mask-image` from MaskBitmapCache), once its key is stable
// (`CacheStabilityGate`), its silhouette is rasterized analytically at downscale factor `k(sigma)` into a shared
// 4 MB ALPHA_8 LRU (`DropShadowCache`) without calling `view.draw` on descendants (zero `Bitmap.Config.HARDWARE`
// risk). Descendant invalidations strictly inside an opaque clipping barrier skip shadow invalidation; color and
// offset changes tint/reposition the cached alpha bitmap without re-blurring.
//
// Level 2 (dynamic silhouette or warm-up / animating key — API 31+):
// For arbitrary subtrees (text, transparent shapes, non-clipping or semi-transparent children, transformed children,
// hardware bitmaps) and while an analytical key is still warming up or animating, records the subtree at `1/k` scale
// (`k = 1` for `sigma < 4`, `k = 2` for `4 <= sigma < 12`, `k = 4` for `sigma >= 12`) into a reusable `RenderNode`
// with `ColorFilter(SRC_IN)` + `BlurEffect(radiusDown)` and draws it scaled by `k` before `super.draw`: 4x–16x
// fewer GPU blur pixels for large radii, zero CPU readback, zero LRU churn, and live silhouette updates every frame.
//
// Views with `alpha < 1` or `clipToOutline == true` (where Android clips `draw()` to the view's bounds/outline) and
// non-`CssViewGroup` leaf views use `view.setRenderEffect(...)` via `Effects.kt`.

package com.margelo.nitro.css

import android.graphics.Bitmap
import android.graphics.BlendMode
import android.graphics.BlendModeColorFilter
import android.graphics.BlurMaskFilter
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.RenderEffect
import android.graphics.RenderNode
import android.graphics.Shader
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.SystemClock
import android.util.Log
import android.util.LruCache
import android.view.View
import androidx.annotation.RequiresApi
import com.margelo.nitro.css.paint.BarrierProps
import com.margelo.nitro.css.paint.BoxGeometry
import com.margelo.nitro.css.paint.BoxPaths
import com.margelo.nitro.css.paint.CacheStabilityGate
import com.margelo.nitro.css.paint.CornerRadius
import com.margelo.nitro.css.paint.DROP_SHADOW_CACHE_BYTES
import com.margelo.nitro.css.paint.DropShadowKey
import com.margelo.nitro.css.paint.DropShadowPlan
import com.margelo.nitro.css.paint.PlatformBackgroundProps
import com.margelo.nitro.css.paint.SilhouettePart
import com.margelo.nitro.css.view.CssViewGroup
import com.margelo.nitro.renderer.ViewState
import kotlin.math.max

/** Optional logcat telemetry (`adb shell setprop log.tag.NucDropShadow DEBUG`) for verifying analytical vs dynamic paths. */
internal object DropShadowStats {
  private const val TAG = "NucDropShadow"
  val on: Boolean = Log.isLoggable(TAG, Log.DEBUG)
  private var hits = 0
  private var blurs = 0
  private var dynamic = 0
  private var skippedInvalidations = 0
  private var lastLogMs = 0L

  fun record(kind: String) {
    if (!on) return
    when (kind) {
      "hit" -> hits++
      "blur" -> blurs++
      "dynamic" -> dynamic++
      "skip" -> skippedInvalidations++
    }
    val now = SystemClock.uptimeMillis()
    if (now - lastLogMs >= 1000L || kind == "blur") {
      lastLogMs = now
      Log.d(TAG, "drop-shadow: analyticalHits=$hits analyticalBlurs=$blurs dynamicDraws=$dynamic skippedInvalidations=$skippedInvalidations")
    }
  }
}

/** Process-wide LRU cache (4 MB, ALPHA_8) for blurred analytical drop-shadow silhouettes. UI thread only. */
internal object DropShadowCache {
  private val shadows = object : LruCache<DropShadowKey, Bitmap>(DROP_SHADOW_CACHE_BYTES) {
    override fun sizeOf(key: DropShadowKey, value: Bitmap): Int = value.allocationByteCount
  }

  /** Returns an already-cached ALPHA_8 shadow bitmap without allocating, or `null` on a miss. */
  fun getIfPresent(key: DropShadowKey): Bitmap? = shadows.get(key)

  fun get(key: DropShadowKey, metrics: DropShadowPlan.Metrics, renderSilhouette: (Canvas) -> Unit): Bitmap? {
    if (!metrics.fitsCache) return null
    shadows.get(key)?.let { return it }
    val raw = Bitmap.createBitmap(metrics.scaledWidth, metrics.scaledHeight, Bitmap.Config.ARGB_8888)
    renderSilhouette(Canvas(raw))
    val alpha = raw.extractAlpha()
    raw.recycle()
    val out = if (metrics.radiusDown > 0f || metrics.padDown > 0) {
      val blurred = Bitmap.createBitmap(metrics.bitmapWidth, metrics.bitmapHeight, Bitmap.Config.ALPHA_8)
      blurred.density = Bitmap.DENSITY_NONE
      val oc = Canvas(blurred)
      val blurPaint = Paint(Paint.ANTI_ALIAS_FLAG).also {
        it.color = Color.BLACK
        if (metrics.radiusDown > 0f) it.maskFilter = BlurMaskFilter(metrics.radiusDown, BlurMaskFilter.Blur.NORMAL)
      }
      oc.drawBitmap(alpha, metrics.padDown.toFloat(), metrics.padDown.toFloat(), blurPaint)
      alpha.recycle()
      blurred
    } else {
      alpha.density = Bitmap.DENSITY_NONE
      alpha
    }
    if (out.allocationByteCount <= DROP_SHADOW_CACHE_BYTES) shadows.put(key, out)
    return out
  }

  /** Drops every cached drop-shadow bitmap (memory trim or tests). */
  fun clear() = shadows.evictAll()
}

internal class DropShadowDrawer(private val host: CssViewGroup) {
  private var offsetX = 0f
  private var offsetY = 0f
  private var blur = 0f
  private var color = 0
  var active = false
    private set

  private var suppress = false
  private var dynamicNode: Any? = null
  private val shadowGate = CacheStabilityGate<DropShadowKey>()
  private val settle = Runnable { if (active && host.isAttachedToWindow) host.invalidate() }
  private val drawPaint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
  private val dstRect = RectF()

  /** Last path taken by [drawBefore] (`"analytical"`, `"dynamic"`, or `"none"`), for bench probe verification. */
  internal var lastPath: String = "none"
    private set
  internal var analyticalDraws: Int = 0
    private set
  internal var analyticalBlurs: Int = 0
    private set
  internal var dynamicDraws: Int = 0
    private set

  fun configure(x: Float, y: Float, b: Float, c: Int, on: Boolean) {
    if (active == on && offsetX == x && offsetY == y && blur == b && color == c) return
    offsetX = x
    offsetY = y
    blur = b
    color = c
    active = on
    if (!on) {
      host.removeCallbacks(settle)
      shadowGate.reset()
      dynamicNode = null
      lastPath = "none"
    }
    host.invalidate()
  }

  /**
   * Called by `CssViewGroup.onDescendantInvalidated`: when `target` is strictly inside an opaque clipping barrier
   * between `target` and `host`, its invalidation cannot alter `host`'s silhouette; otherwise `host` must redraw its
   * shadow.
   */
  fun onDescendantInvalidated(target: View) {
    if (!active) return
    var p = target.parent
    while (p is View) {
      if (isOpaqueClippedBarrier(p)) {
        DropShadowStats.record("skip")
        return
      }
      if (p === host) break
      p = p.parent
    }
    host.invalidate()
  }

  /** Called on structural child add/remove or host size change. */
  fun markDirty() {
    if (active) host.invalidate()
  }

  fun drawBefore(canvas: Canvas, drawSuper: (Canvas) -> Unit) {
    if (!active || suppress) return
    val w = host.width
    val h = host.height
    if (w <= 0 || h <= 0) return
    val d = host.resources.displayMetrics.density
    val sigma = max(blur, 0f) * d / 2f
    val dx = offsetX * d
    val dy = offsetY * d
    val metrics = DropShadowPlan.Metrics.of(w, h, sigma)

    val analytical = analyze(host)
    if (analytical != null) {
      val key = DropShadowKey.of(w, h, sigma, metrics.downscale, analytical.parts)
      val now = SystemClock.uptimeMillis()
      val hit = DropShadowCache.getIfPresent(key)
      val bmp = if (hit != null) {
        shadowGate.record(key, now)
        host.removeCallbacks(settle)
        DropShadowStats.record("hit")
        hit
      } else if (DropShadowPlan.shouldBakeAnalytical(shadowGate.record(key, now), Build.VERSION.SDK_INT, canvas.isHardwareAccelerated)) {
        host.removeCallbacks(settle)
        DropShadowCache.get(key, metrics) { sc ->
          analyticalBlurs++
          DropShadowStats.record("blur")
          renderAnalytical(sc, analytical, metrics.downscale)
        }
      } else {
        host.removeCallbacks(settle)
        host.postDelayed(settle, CacheStabilityGate.DEFAULT_STABLE_MS)
        null
      }
      if (bmp != null) {
        dynamicNode = null
        drawPaint.color = color
        val padPx = metrics.padPx
        val k = metrics.downscale.toFloat()
        dstRect.set(dx - padPx, dy - padPx, dx - padPx + bmp.width * k, dy - padPx + bmp.height * k)
        canvas.drawBitmap(bmp, null, dstRect, drawPaint)
        lastPath = "analytical"
        analyticalDraws++
        return
      }
    } else {
      host.removeCallbacks(settle)
      shadowGate.reset()
    }

    if (Build.VERSION.SDK_INT >= 31 && canvas.isHardwareAccelerated) {
      drawDynamicRenderNode(canvas, metrics, dx, dy, drawSuper)
      lastPath = "dynamic"
      dynamicDraws++
      DropShadowStats.record("dynamic")
    } else if (Build.VERSION.SDK_INT < 31) {
      CssPaint.report("filter: drop-shadow() needs Android 12 (API 31) or later")
    }
  }

  @RequiresApi(31)
  private fun drawDynamicRenderNode(
    canvas: Canvas,
    metrics: DropShadowPlan.Metrics,
    dx: Float,
    dy: Float,
    drawSuper: (Canvas) -> Unit,
  ) {
    val node = (dynamicNode as? RenderNode) ?: RenderNode("css drop-shadow").also { dynamicNode = it }
    node.setPosition(0, 0, metrics.bitmapWidth, metrics.bitmapHeight)
    var effect: RenderEffect = RenderEffect.createColorFilterEffect(BlendModeColorFilter(color, BlendMode.SRC_IN))
    if (metrics.radiusDown > 0f) {
      effect = RenderEffect.createBlurEffect(metrics.radiusDown, metrics.radiusDown, effect, Shader.TileMode.DECAL)
    }
    node.setRenderEffect(effect)
    val k = metrics.downscale.toFloat()
    val rec = node.beginRecording()
    rec.translate(metrics.padDown.toFloat(), metrics.padDown.toFloat())
    if (metrics.downscale > 1) rec.scale(1f / k, 1f / k)
    suppress = true
    try {
      drawSuper(rec)
    } finally {
      suppress = false
    }
    node.endRecording()

    val save = canvas.save()
    canvas.translate(dx - metrics.padPx, dy - metrics.padPx)
    if (metrics.downscale > 1) canvas.scale(k, k)
    canvas.drawRenderNode(node)
    canvas.restoreToCount(save)
  }

  private class AnalyticalPlan(
    val parts: List<SilhouettePart>,
    val masks: List<MaskDrawable?>,
  )

  /**
   * Checks whether `host`'s alpha silhouette is fully determined by opaque clipping barriers (either `host` itself,
   * or all of its visible direct children when `host` paints no background/border/shadow of its own).
   */
  private fun analyze(host: CssViewGroup): AnalyticalPlan? {
    // Subcase A: `host` itself is an opaque clipping barrier (its own box covers all children).
    // Note: if `host` has its own `mask-image`, CSS applies `filter: drop-shadow` BEFORE `mask-image`, so the
    // unmasked silhouette is `host`'s outer box (and `host`'s MaskDrawable subsequently cuts both content and shadow).
    if (isOpaqueClippedBarrier(host)) {
      val part = partOf(host, left = 0, top = 0, includeMask = false) ?: return null
      return AnalyticalPlan(listOf(part.first), listOf(null))
    }

    // Subcase B: `host` has no own background/border/shadow/outline/mask and every visible child is an untransformed
    // opaque clipping barrier (e.g. `.bp-pass` wrapping `.bp-ticket`).
    if (host.foreground != null) return null
    val hostBox = host.background as? BoxDrawable
    if (hostBox != null) {
      val hs = hostBox.spec
      if (hs != null && (hs.background != null || hs.layers.isNotEmpty() || hs.shadows.isNotEmpty() || hs.widths.any { it > 0 })) {
        return null
      }
      if (!isEmptyPlatformBackground(hostBox.drawable, host)) return null
    } else if (!isEmptyPlatformBackground(host.background, host)) {
      return null
    }

    val childCount = host.childCount
    if (childCount == 0) return null
    val parts = ArrayList<SilhouettePart>(childCount)
    val masks = ArrayList<MaskDrawable?>(childCount)
    for (i in 0 until childCount) {
      val child = host.getChildAt(i)
      if (child.visibility != View.VISIBLE || child.alpha <= 0f) continue
      if (child.width <= 0 || child.height <= 0) continue
      if (!child.matrix.isIdentity) return null
      if (Build.VERSION.SDK_INT >= 29 && child.animationMatrix != null) return null
      if (!isOpaqueClippedBarrier(child)) return null
      val part = partOf(child, left = child.left, top = child.top, includeMask = true) ?: return null
      parts.add(part.first)
      masks.add(part.second)
    }
    if (parts.isEmpty()) return null
    return AnalyticalPlan(parts, masks)
  }

  private fun partOf(v: View, left: Int, top: Int, includeMask: Boolean): Pair<SilhouettePart, MaskDrawable?>? {
    val w = v.width
    val h = v.height
    if (w <= 0 || h <= 0) return null
    val d = v.resources.displayMetrics.density
    val boxDrawable = v.background as? BoxDrawable
    val spec = boxDrawable?.spec
    val radii = spec?.radii ?: List(4) { CornerRadius.ZERO }
    val continuous = spec?.continuous ?: false
    val maskDrawable = if (includeMask) (v.foreground as? MaskDrawable) else null
    val maskKey = if (maskDrawable != null) {
      maskDrawable.cacheKey(w, h) ?: return null
    } else {
      null
    }
    return SilhouettePart(
      left = left,
      top = top,
      width = w,
      height = h,
      density = d,
      radii = radii,
      continuous = continuous,
      maskKey = maskKey,
    ) to maskDrawable
  }

  private fun renderAnalytical(canvas: Canvas, plan: AnalyticalPlan, downscale: Int) {
    val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).also {
      it.color = Color.BLACK
      it.style = Paint.Style.FILL
    }
    // Software Canvas treats `ALPHA_8` bitmaps as coverage masks, so `DST_IN` skips zero-alpha mask pixels instead
    // of clearing them; clipping to the box's outer path and drawing the `ALPHA_8` mask in solid black with SRC_OVER
    // produces the exact masked silhouette without needing an offscreen `saveLayer`.
    val maskPaint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG).also {
      it.color = Color.BLACK
    }
    val k = downscale.toFloat()
    val partRect = RectF()
    val path = Path()
    if (downscale > 1) canvas.scale(1f / k, 1f / k)
    for (i in plan.parts.indices) {
      val part = plan.parts[i]
      val maskDrawable = plan.masks[i]
      val save = canvas.save()
      canvas.translate(part.left.toFloat(), part.top.toFloat())
      val d = part.density
      val g = BoxGeometry(part.width / d.toDouble(), part.height / d.toDouble(), radii = part.radii)
      AndroidPathSink.fill(path, BoxPaths.outerShape(g, part.continuous), d)
      val alphaBmp = maskDrawable?.cachedAlphaBitmap(part.width, part.height)
      if (alphaBmp != null) {
        canvas.clipPath(path)
        partRect.set(0f, 0f, part.width.toFloat(), part.height.toFloat())
        canvas.drawBitmap(alphaBmp, null, partRect, maskPaint)
      } else {
        canvas.drawPath(path, fillPaint)
      }
      canvas.restoreToCount(save)
    }
  }

  companion object {
    /** Whether `view` can draw its `drop-shadow` via [DropShadowDrawer] without Android clipping outer shadow pixels. */
    fun supports(view: View, box: BoxStyle?): Boolean {
      if (view !is CssViewGroup) return false
      if (view.alpha < 1f) return false
      if (view.clipToOutline) return false
      if (box?.clipsContent == true && (box.cornerRadius ?: 0f) > 0f) return false
      return true
    }

    /** Whether `drawable` (the host's NitroUI platform background) paints nothing. */
    internal fun isEmptyPlatformBackground(drawable: Drawable?, view: View): Boolean {
      if (drawable == null) return PlatformBackgroundProps(isNull = true).isEmpty
      if (drawable is ColorDrawable) {
        return PlatformBackgroundProps(isTransparentColor = (drawable.color ushr 24) == 0).isEmpty
      }
      if (drawable is GradientDrawable) {
        val state = view.tag as? ViewState
        val fill = drawable.color
        val hasVisibleFill = fill != null && (fill.isStateful || (fill.defaultColor ushr 24) != 0)
        val hasVisibleStroke = state != null && (
          (state.borderWidth ?: 0.0) > 0.0 ||
            (state.borderColor != null && (ViewState.colorToArgb(state.borderColor!!) ushr 24) != 0)
        )
        return PlatformBackgroundProps(
          isGradientDrawable = true,
          hasGradientColors = drawable.colors != null,
          hasVisibleFillColor = hasVisibleFill,
          hasHostViewState = state != null,
          hasVisibleStroke = hasVisibleStroke,
        ).isEmpty
      }
      return PlatformBackgroundProps().isEmpty
    }

    /** Conservative runtime evaluation of [BarrierProps.isOpaqueClippedBarrier]. */
    fun isOpaqueClippedBarrier(v: View): Boolean {
      val paint = CssPaint.existing(v)
      val box = paint?.box
      val boxDrawable = v.background as? BoxDrawable
      val concealed = boxDrawable?.concealed == true
      val hasOutline = v.foreground is OutlineDrawable || (v.foreground as? MaskDrawable)?.drawable is OutlineDrawable
      val opaqueBg = when {
        boxDrawable != null -> boxDrawable.hasOpaqueBackground
        v.background is ColorDrawable -> ((v.background as ColorDrawable).color ushr 24) == 0xFF
        else -> false
      }
      val clips = ((v as? CssViewGroup)?.childClip != null) ||
        v.clipToOutline ||
        ((v.tag as? ViewState)?.clipsToBounds == true) ||
        (box?.clipsContent == true && v is CssViewGroup)
      val hasOuterShadow = boxDrawable?.hasOuterShadow == true
      return BarrierProps(
        visible = v.visibility == View.VISIBLE,
        concealed = concealed,
        opaqueAlpha = v.alpha >= 1f,
        clipsContent = clips,
        opaqueBackground = opaqueBg,
        hasOuterShadow = hasOuterShadow,
        hasOutline = hasOutline,
      ).isOpaqueClippedBarrier
    }
  }
}
