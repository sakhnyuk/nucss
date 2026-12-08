// Platform-independent cache key and byte budget for `mask-image` ALPHA_8 bitmaps (MaskMasks.kt, MaskDrawable.kt).

package com.margelo.nitro.css.paint

/** Byte budget for cached ALPHA_8 mask bitmaps (1 byte per pixel). */
internal const val MASK_BITMAP_BYTES = 4 * 1024 * 1024

/**
 * Identity of a rasterized `mask-image` alpha bitmap: views with identical mask layers, resolved stop colors,
 * loaded image generations and box geometry share one ALPHA_8 bitmap in [MaskBitmapCache].
 */
internal data class MaskBitmapKey(
  val widthPx: Int,
  val heightPx: Int,
  val density: Float,
  val widths: List<Double>,
  val radii: List<CornerRadius>,
  val continuous: Boolean,
  val layers: List<Layer>,
  val stops: List<List<ResolvedStopKey>>,
  /** `CssImages.loadedGeneration(index)` for each `LayerImage.Image` layer (`-1` while still loading). */
  val imageGenerations: List<Int>,
  /** True when any mask image layer is backed by `Bitmap.Config.HARDWARE` (cannot draw onto a software `Canvas`). */
  val hasHardwareImage: Boolean = false,
) {
  /** ALPHA_8: 1 byte per pixel. */
  val bytes: Long get() = widthPx.toLong() * heightPx.toLong()

  /** Whether this mask fits within [MASK_BITMAP_BYTES]. */
  val fitsCache: Boolean get() = widthPx > 0 && heightPx > 0 && bytes in 1L..MASK_BITMAP_BYTES

  /** Whether this mask can be stored in the cache (within budget, no hardware bitmaps and no pending async images). */
  val cacheable: Boolean get() = fitsCache && !hasHardwareImage && imageGenerations.none { it < 0 }

  companion object {
    private val ZERO_WIDTHS = listOf(0.0, 0.0, 0.0, 0.0)
    private val ZERO_RADII = List(4) { CornerRadius.ZERO }

    fun of(
      widthPx: Int,
      heightPx: Int,
      density: Float,
      widths: List<Double>,
      radii: List<CornerRadius>,
      continuous: Boolean,
      layers: List<Layer>,
      layerStops: List<List<GradientRamp.Stop>>,
      imageGenerations: List<Int>,
      hasHardwareImage: Boolean = false,
    ): MaskBitmapKey {
      val needsBox = layers.any { it.clip != CssLayerClip.BORDER_BOX.code } || radii.any { !it.isZero }
      return MaskBitmapKey(
        widthPx = widthPx,
        heightPx = heightPx,
        density = density,
        widths = if (needsBox) widths else ZERO_WIDTHS,
        radii = if (needsBox) radii else ZERO_RADII,
        continuous = if (needsBox) continuous else false,
        layers = layers,
        stops = layerStops.map { list -> list.map(ResolvedStopKey::of) },
        imageGenerations = imageGenerations,
        hasHardwareImage = hasHardwareImage,
      )
    }
  }
}
