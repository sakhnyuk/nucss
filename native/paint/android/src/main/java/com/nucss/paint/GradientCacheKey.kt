// Platform-independent keys and single-period descriptors for cached repeating gradients
// (ConicRepeatShader.kt, GradientCache.kt, paint/Backgrounds.kt).

package com.nucss.paint
/** Base byte budget for cached repeating-gradient tiles and composite backgrounds (ARGB_8888, 4 bytes per pixel). */
const val GRADIENT_CACHE_BYTES = 8 * 1024 * 1024

/** Upper bound for display-scaled gradient cache budget on high-resolution tablets (e.g. 1600x2560). */
const val GRADIENT_CACHE_MAX_BYTES = 24 * 1024 * 1024

/** Computes the cache byte budget for a display of `displayWidth × displayHeight` pixels, clamped to `[8 MB, 24 MB]`. */
fun gradientCacheBudget(displayWidth: Int, displayHeight: Int): Int {
  val pixels = displayWidth.toLong().coerceAtLeast(0L) * displayHeight.toLong().coerceAtLeast(0L)
  val scaled = pixels * 6L
  return scaled.coerceIn(GRADIENT_CACHE_BYTES.toLong(), GRADIENT_CACHE_MAX_BYTES.toLong()).toInt()
}

/** Maximum byte size of any single entry in `GradientCache` so one giant view cannot evict the whole cache. */
fun gradientCacheMaxEntryBytes(budgetBytes: Int = GRADIENT_CACHE_BYTES): Int = budgetBytes / 4

/** Maximum stops per period supported by the AGSL repeating-conic RuntimeShader. */
const val MAX_AGSL_STOPS = 32

/** Minimum total tile draws across all background layers to trigger composite bitmap caching under `GradientCache` + `CacheStabilityGate`. */
const val BACKGROUND_CACHE_TILE_THRESHOLD = 8

/** Minimum background-image layer count to trigger composite bitmap caching under `GradientCache` + `CacheStabilityGate`. */
const val BACKGROUND_CACHE_LAYER_THRESHOLD = 4

/**
 * Whether a gradient-only background stack (with no external `url()` images) should be baked into
 * `GradientCache` once its [CacheStabilityGate] settles.
 *
 * - Always caches blended stacks (`background-blend-mode` avoids per-frame `saveLayer`).
 * - Caches multi-tile (`totalTileCount >= 8`, repeating tiled layers) and dense multi-layer
 *   (`layerCount >= 4`) stacks under the shared LRU budget.
 * - Caches multi-layer repeating-gradient stacks (`layerCount >= 2 && hasRepeatingGradient`),
 *   including repeating-conic stacks so mobile GPUs blit one cached bitmap per scroll/transform
 *   frame instead of executing a full-box repeating-conic fragment shader every frame.
 */
fun shouldCacheBackgroundStack(
  hasBox: Boolean,
  hasImage: Boolean,
  blends: Boolean,
  layerCount: Int,
  hasRepeatingGradient: Boolean,
  totalTileCount: Int,
): Boolean {
  if (!hasBox || hasImage || layerCount <= 0) return false
  if (blends) return true
  if (totalTileCount >= BACKGROUND_CACHE_TILE_THRESHOLD) return true
  if (layerCount >= BACKGROUND_CACHE_LAYER_THRESHOLD) return true
  if (layerCount >= 2 && hasRepeatingGradient) return true
  return false
}

/**
 * One period of a repeating conic gradient: start position (`first`) and `period` length in turns,
 * the densified stop ramp normalized to `0…1` within that period, and the span-weighted premultiplied
 * average color used when a period becomes smaller than a pixel near the center.
 */
data class ConicPeriod(
  val first: Double,
  val period: Double,
  val positions: FloatArray,
  val colors: IntArray,
  val averageColor: Int,
) {
  /** Whether the single-period AGSL RuntimeShader can draw this gradient directly on API 33+. */
  val fitsAgsl: Boolean
    get() = period > 1e-9 && positions.size in 2..MAX_AGSL_STOPS && positions.size == colors.size

  override fun equals(other: Any?): Boolean {
    if (this === other) return true
    if (other !is ConicPeriod) return false
    return first == other.first &&
      period == other.period &&
      averageColor == other.averageColor &&
      positions.contentEquals(other.positions) &&
      colors.contentEquals(other.colors)
  }

  override fun hashCode(): Int {
    var r = first.hashCode()
    r = 31 * r + period.hashCode()
    r = 31 * r + positions.contentHashCode()
    r = 31 * r + colors.contentHashCode()
    r = 31 * r + averageColor
    return r
  }
}

/**
 * Cache key for a compiled AGSL `RuntimeShader` (`ConicRepeatShader.kt`, API 33+).
 */
data class ConicShaderKey(
  val scale: Float,
  val cx: Double,
  val cy: Double,
  val fromDegrees: Double,
  val period: ConicPeriod,
)

/**
 * Cache key for a rasterized repeating-conic tile (`GradientCache.kt`, API 26–32 and fallback).
 */
data class GradientTileKey(
  val tileWidthPx: Int,
  val tileHeightPx: Int,
  val scale: Float,
  val cx: Double,
  val cy: Double,
  val fromDegrees: Double,
  val first: Double,
  val period: Double,
  val positions: FloatArray,
  val colors: IntArray,
) {
  /** ARGB_8888: 4 bytes per pixel. */
  val bytes: Long get() = tileWidthPx.toLong() * tileHeightPx.toLong() * 4L

  /** Whether a tile of this size fits within the single-entry cap (`budgetBytes / 4`). */
  fun fitsBudget(budgetBytes: Int = GRADIENT_CACHE_BYTES): Boolean =
    tileWidthPx > 0 && tileHeightPx > 0 && bytes in 1L..gradientCacheMaxEntryBytes(budgetBytes).toLong()

  /** Whether a tile of this size fits within the default single-entry cap ([GRADIENT_CACHE_BYTES] / 4). */
  val fitsCache: Boolean get() = fitsBudget(GRADIENT_CACHE_BYTES)

  override fun equals(other: Any?): Boolean {
    if (this === other) return true
    if (other !is GradientTileKey) return false
    return tileWidthPx == other.tileWidthPx &&
      tileHeightPx == other.tileHeightPx &&
      scale == other.scale &&
      cx == other.cx &&
      cy == other.cy &&
      fromDegrees == other.fromDegrees &&
      first == other.first &&
      period == other.period &&
      positions.contentEquals(other.positions) &&
      colors.contentEquals(other.colors)
  }

  override fun hashCode(): Int {
    var r = tileWidthPx
    r = 31 * r + tileHeightPx
    r = 31 * r + scale.hashCode()
    r = 31 * r + cx.hashCode()
    r = 31 * r + cy.hashCode()
    r = 31 * r + fromDegrees.hashCode()
    r = 31 * r + first.hashCode()
    r = 31 * r + period.hashCode()
    r = 31 * r + positions.contentHashCode()
    r = 31 * r + colors.contentHashCode()
    return r
  }

  companion object {
    fun ofConic(
      tileWidthPx: Int,
      tileHeightPx: Int,
      scale: Float,
      cx: Double,
      cy: Double,
      fromDegrees: Double,
      period: ConicPeriod,
    ): GradientTileKey = GradientTileKey(
      tileWidthPx = tileWidthPx,
      tileHeightPx = tileHeightPx,
      scale = scale,
      cx = cx,
      cy = cy,
      fromDegrees = fromDegrees,
      first = period.first,
      period = period.period,
      positions = period.positions,
      colors = period.colors,
    )
  }
}

/** Resolved stop identity (position + exact color space and channels) for cache keys. */
data class ResolvedStopKey(
  val position: Double,
  val space: ColorSpaceCode,
  val c0: Double?,
  val c1: Double?,
  val c2: Double?,
  val alpha: Double?,
) {
  companion object {
    fun of(stop: GradientRamp.Stop): ResolvedStopKey = ResolvedStopKey(
      position = stop.position,
      space = stop.color.space,
      c0 = stop.color.channels.c[0],
      c1 = stop.color.channels.c[1],
      c2 = stop.color.channels.c[2],
      alpha = stop.color.channels.alpha,
    )
  }
}

/**
 * Cache key for a composite background stack (`background-color` + `background-image` layers + `background-blend-mode`)
 * baked once into an ARGB_8888 bitmap when a box uses `background-blend-mode` or multi-layer repeating gradients.
 */
data class BackgroundLayerKey(
  val widthPx: Int,
  val heightPx: Int,
  val density: Float,
  val widths: List<Double>,
  val radii: List<CornerRadius>,
  val continuous: Boolean,
  val background: Int?,
  val layers: List<Layer>,
  val stops: List<List<ResolvedStopKey>>,
) {
  /** ARGB_8888: 4 bytes per pixel. */
  val bytes: Long get() = widthPx.toLong() * heightPx.toLong() * 4L

  /** Whether this baked background fits within the single-entry cap (`budgetBytes / 4`). */
  fun fitsBudget(budgetBytes: Int = GRADIENT_CACHE_BYTES): Boolean =
    widthPx > 0 && heightPx > 0 && bytes in 1L..gradientCacheMaxEntryBytes(budgetBytes).toLong()

  /** Whether this baked background fits within the default single-entry cap ([GRADIENT_CACHE_BYTES] / 4). */
  val fitsCache: Boolean get() = fitsBudget(GRADIENT_CACHE_BYTES)

  companion object {
    fun of(
      widthPx: Int,
      heightPx: Int,
      density: Float,
      widths: List<Double>,
      radii: List<CornerRadius>,
      continuous: Boolean,
      background: Int?,
      layers: List<Layer>,
      layerStops: List<List<GradientRamp.Stop>>,
    ): BackgroundLayerKey = BackgroundLayerKey(
      widthPx = widthPx,
      heightPx = heightPx,
      density = density,
      widths = widths,
      radii = radii,
      continuous = continuous,
      background = background,
      layers = layers,
      stops = layerStops.map { list -> list.map(ResolvedStopKey::of) },
    )
  }
}
