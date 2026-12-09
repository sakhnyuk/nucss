// Platform-independent specification of a painted box (BoxDrawable.kt, BoxStyle.kt).
// Structural equality lets BoxDrawable skip rebuilding paths/shaders/caches when unrelated styles update, while
// tracking async image load generations so `background-image: url()` repaints as soon as an image finishes loading.

package com.margelo.nitro.css.paint

/** What the box draws, its colors resolved for the view's scheme; lengths in dp. */
internal class BoxSpec(
  val density: Float,
  /** Border widths: top, right, bottom, left. */
  val widths: List<Double>,
  /** Corner radii: top-left, top-right, bottom-right, bottom-left. */
  val radii: List<CornerRadius>,
  /** `corner-shape: squircle`. */
  val continuous: Boolean,
  /** The view's own background is clipped to the box's corners (NitroUI doesn't round it to them). */
  val clipPlatform: Boolean,
  /** `background-color`; `null`: none. */
  val background: Int?,
  /** `border-*-style` codes and resolved `border-*-color`s, per side. */
  val borderStyles: IntArray,
  val borderColors: IntArray,
  /** `box-shadow`, the first on top, and each one's color. */
  val shadows: List<Shadow>,
  val shadowColors: IntArray,
  /** `background-image`, the first on top, and each gradient's stops resolved. */
  val layers: List<Layer>,
  val layerStops: List<List<GradientRamp.Stop>>,
  /** `CssImages.loadedGeneration(index)` for each `LayerImage.Image` layer (`-1` while not loaded yet). */
  val imageGenerations: List<Int> = emptyList(),
) {
  val stopKeys: List<List<ResolvedStopKey>> =
    if (layerStops.isEmpty()) emptyList() else layerStops.map { list -> list.map(ResolvedStopKey::of) }

  override fun equals(other: Any?): Boolean {
    if (this === other) return true
    if (other !is BoxSpec) return false
    return density == other.density &&
      widths == other.widths &&
      radii == other.radii &&
      continuous == other.continuous &&
      clipPlatform == other.clipPlatform &&
      background == other.background &&
      borderStyles.contentEquals(other.borderStyles) &&
      borderColors.contentEquals(other.borderColors) &&
      shadows == other.shadows &&
      shadowColors.contentEquals(other.shadowColors) &&
      layers == other.layers &&
      stopKeys == other.stopKeys &&
      imageGenerations == other.imageGenerations
  }

  override fun hashCode(): Int {
    var r = density.hashCode()
    r = 31 * r + widths.hashCode()
    r = 31 * r + radii.hashCode()
    r = 31 * r + continuous.hashCode()
    r = 31 * r + clipPlatform.hashCode()
    r = 31 * r + (background ?: 0)
    r = 31 * r + borderStyles.contentHashCode()
    r = 31 * r + borderColors.contentHashCode()
    r = 31 * r + shadows.hashCode()
    r = 31 * r + shadowColors.contentHashCode()
    r = 31 * r + layers.hashCode()
    r = 31 * r + stopKeys.hashCode()
    r = 31 * r + imageGenerations.hashCode()
    return r
  }
}
