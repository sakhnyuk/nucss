// Platform-independent planning, downscale metrics, cache keys and opaque-barrier predicates for `filter: drop-shadow()`
// (DropShadowDrawer.kt).

package com.nucss.paint
import kotlin.math.ceil

/** Byte budget for cached blurred ALPHA_8 drop-shadow bitmaps (1 byte per pixel). */
const val DROP_SHADOW_CACHE_BYTES = 4 * 1024 * 1024

object DropShadowPlan {
  /**
   * Downscale factor `k` chosen from Gaussian deviation `sigma` (pixels):
   * - `sigma < 4`: full resolution (`k = 1`) for crisp/tight shadows;
   * - `4 <= sigma < 12`: half resolution (`k = 2`, 4x fewer pixels);
   * - `sigma >= 12`: quarter resolution (`k = 4`, 16x fewer pixels; max channel error <= 2/255 vs full-res RenderEffect).
   */
  fun downscaleFactor(sigma: Float): Int = when {
    sigma >= 12f -> 4
    sigma >= 4f -> 2
    else -> 1
  }

  /** Android BlurMaskFilter / RenderEffect radius for Gaussian deviation `sigma` (Skia: σ = 0.57735 r + 0.5). */
  fun blurRadius(sigma: Float): Float = ((sigma - 0.5f) / 0.57735f).coerceAtLeast(0f)

  /** Downscaled canvas and padded blurred-bitmap geometry for a view `widthPx × heightPx` with blur deviation `sigma`. */
  data class Metrics(
    val downscale: Int,
    val sigmaDown: Float,
    val radiusDown: Float,
    val padDown: Int,
    val scaledWidth: Int,
    val scaledHeight: Int,
    val bitmapWidth: Int,
    val bitmapHeight: Int,
  ) {
    /** ALPHA_8: 1 byte per pixel. */
    val bytes: Long get() = bitmapWidth.toLong() * bitmapHeight.toLong()

    /** Whether the blurred ALPHA_8 bitmap fits within [DROP_SHADOW_CACHE_BYTES]. */
    val fitsCache: Boolean get() = bitmapWidth > 0 && bitmapHeight > 0 && bytes in 1L..DROP_SHADOW_CACHE_BYTES

    /** Blur padding in full-resolution view pixels. */
    val padPx: Float get() = padDown * downscale.toFloat()

    companion object {
      fun of(widthPx: Int, heightPx: Int, sigma: Float): Metrics {
        val clampedSigma = sigma.coerceAtLeast(0f)
        val k = downscaleFactor(clampedSigma)
        val sigmaDown = clampedSigma / k
        val radiusDown = blurRadius(sigmaDown)
        val padDown = if (sigmaDown > 0f) ceil(4f * sigmaDown).toInt() + 2 else 0
        val sw = ceil(widthPx.toFloat() / k).toInt().coerceAtLeast(1)
        val sh = ceil(heightPx.toFloat() / k).toInt().coerceAtLeast(1)
        return Metrics(
          downscale = k,
          sigmaDown = sigmaDown,
          radiusDown = radiusDown,
          padDown = padDown,
          scaledWidth = sw,
          scaledHeight = sh,
          bitmapWidth = sw + 2 * padDown,
          bitmapHeight = sh + 2 * padDown,
        )
      }
    }
  }

  /**
   * Whether an analytical shadow miss should bake immediately instead of waiting for [CacheStabilityGate]:
   * whenever the gate already passed, OR when no dynamic `RenderNode` fallback exists (API < 31 or software canvas).
   */
  fun shouldBakeAnalytical(gateReady: Boolean, sdkInt: Int, hardwareAccelerated: Boolean): Boolean =
    gateReady || sdkInt < 31 || !hardwareAccelerated

  /**
   * State transition for `View.setWillNotDraw` ownership around [DropShadowDrawer]: Android `ViewGroup`
   * leaves `WILL_NOT_DRAW = true` whenever it has no background or foreground drawable, which skips
   * `View.draw(Canvas)` (and therefore `DropShadowDrawer.drawBefore`) completely.
   */
  data class WillNotDrawTransition(
    val clearFlag: Boolean,
    val restoreFlag: Boolean,
    val nextCleared: Boolean,
  )

  fun willNotDrawTransition(
    active: Boolean,
    hostWillNotDraw: Boolean,
    wasCleared: Boolean,
  ): WillNotDrawTransition =
    if (active) {
      if (hostWillNotDraw) {
        WillNotDrawTransition(clearFlag = true, restoreFlag = false, nextCleared = true)
      } else {
        WillNotDrawTransition(clearFlag = false, restoreFlag = false, nextCleared = wasCleared)
      }
    } else {
      WillNotDrawTransition(clearFlag = false, restoreFlag = wasCleared, nextCleared = false)
    }
}

/**
 * Conservative predicate for an opaque clipping barrier: any descendant invalidation strictly inside a view satisfying
 * [isOpaqueClippedBarrier] cannot alter any pixel of the barrier's alpha silhouette (even when the barrier carries a
 * `mask-image`, because the mask depends only on the barrier's own geometry and mask spec).
 */
data class BarrierProps(
  val visible: Boolean,
  val concealed: Boolean,
  val opaqueAlpha: Boolean,
  val clipsContent: Boolean,
  val opaqueBackground: Boolean,
  val hasOuterShadow: Boolean,
  val hasOutline: Boolean,
) {
  val isOpaqueClippedBarrier: Boolean
    get() = visible && !concealed && opaqueAlpha && clipsContent && opaqueBackground && !hasOuterShadow && !hasOutline
}

/**
 * Conservative predicate for whether a host view's platform background drawable paints nothing (Subcase B of
 * analytical `drop-shadow()`). NitroUI's `ViewState.bind` always attaches an empty `GradientDrawable` to every view;
 * treating a colourless, strokeless `ViewState`-owned `GradientDrawable` as empty lets wrapper views like `.bp-pass`
 * and `.fb-shadow-wrap` use the cached `ALPHA_8` silhouette path.
 */
data class PlatformBackgroundProps(
  val isNull: Boolean = false,
  val isTransparentColor: Boolean = false,
  val isGradientDrawable: Boolean = false,
  val hasGradientColors: Boolean = false,
  val hasVisibleFillColor: Boolean = false,
  val hasHostViewState: Boolean = false,
  val hasVisibleStroke: Boolean = false,
) {
  val isEmpty: Boolean
    get() = when {
      isNull -> true
      isTransparentColor -> true
      isGradientDrawable -> hasHostViewState && !hasGradientColors && !hasVisibleFillColor && !hasVisibleStroke
      else -> false
    }
}

/** One opaque-barrier shape contributing to an analytical drop-shadow silhouette. */
data class SilhouettePart(
  val left: Int,
  val top: Int,
  val width: Int,
  val height: Int,
  val density: Float,
  val radii: List<CornerRadius>,
  val continuous: Boolean,
  val maskKey: MaskBitmapKey?,
)

/**
 * Cache key for a blurred ALPHA_8 drop-shadow bitmap: intentionally omits `shadow.color` and `(offsetX, offsetY)`
 * so color-scheme switches and offset animations reuse the blurred alpha mask without re-blurring.
 */
data class DropShadowKey(
  val widthPx: Int,
  val heightPx: Int,
  val sigmaBits: Int,
  val downscale: Int,
  val parts: List<SilhouettePart>,
) {
  companion object {
    fun of(widthPx: Int, heightPx: Int, sigma: Float, downscale: Int, parts: List<SilhouettePart>): DropShadowKey =
      DropShadowKey(
        widthPx = widthPx,
        heightPx = heightPx,
        sigmaBits = sigma.coerceAtLeast(0f).toBits(),
        downscale = downscale,
        parts = parts,
      )
  }
}
