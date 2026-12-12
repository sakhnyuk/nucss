// Platform-independent specification of a painted box (BoxDrawable.kt, BoxStyle.kt).
// Structural equality lets BoxDrawable skip rebuilding paths/shaders/caches when unrelated styles update, while
// tracking async image load generations so `background-image: url()` repaints as soon as an image finishes loading.

package com.nucss.paint
/** What the box draws, its colors resolved for the view's scheme; lengths in dp. */
class BoxSpec(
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

/**
 * Zero-allocation geometry stamp for `BoxStyle.updateChildClip`: stores the last built inner-clip
 * parameters as primitives so steady-state updates skip `BoxPaths.innerShape` + `Path` allocation.
 */
internal class ChildClipCache {
  var valid: Boolean = false
    private set
  private var width = 0
  private var height = 0
  private var density = 0f
  private var squircle = false
  private var w0 = 0.0
  private var w1 = 0.0
  private var w2 = 0.0
  private var w3 = 0.0
  private var r0x = 0.0
  private var r0y = 0.0
  private var r1x = 0.0
  private var r1y = 0.0
  private var r2x = 0.0
  private var r2y = 0.0
  private var r3x = 0.0
  private var r3y = 0.0

  fun matches(
    width: Int,
    height: Int,
    density: Float,
    squircle: Boolean,
    w0: Double,
    w1: Double,
    w2: Double,
    w3: Double,
    r0: CornerRadius,
    r1: CornerRadius,
    r2: CornerRadius,
    r3: CornerRadius,
  ): Boolean =
    valid &&
      this.width == width &&
      this.height == height &&
      this.density == density &&
      this.squircle == squircle &&
      this.w0 == w0 &&
      this.w1 == w1 &&
      this.w2 == w2 &&
      this.w3 == w3 &&
      this.r0x == r0.x &&
      this.r0y == r0.y &&
      this.r1x == r1.x &&
      this.r1y == r1.y &&
      this.r2x == r2.x &&
      this.r2y == r2.y &&
      this.r3x == r3.x &&
      this.r3y == r3.y

  fun update(
    width: Int,
    height: Int,
    density: Float,
    squircle: Boolean,
    w0: Double,
    w1: Double,
    w2: Double,
    w3: Double,
    r0: CornerRadius,
    r1: CornerRadius,
    r2: CornerRadius,
    r3: CornerRadius,
  ) {
    this.width = width
    this.height = height
    this.density = density
    this.squircle = squircle
    this.w0 = w0
    this.w1 = w1
    this.w2 = w2
    this.w3 = w3
    this.r0x = r0.x
    this.r0y = r0.y
    this.r1x = r1.x
    this.r1y = r1.y
    this.r2x = r2.x
    this.r2y = r2.y
    this.r3x = r3.x
    this.r3y = r3.y
    this.valid = true
  }

  fun clear() {
    valid = false
  }
}

/**
 * Maintains the set of paint records that currently need theme/configuration trait updates
 * (`CssPaint.dynamicPaints`), supporting idle eviction when a finite motion completes and
 * re-registration when a new animation or trait-dependent style activates.
 */
internal class DynamicPaintTracker<K : Any, V : Any> {
  private val entries = java.util.WeakHashMap<K, V>()

  val size: Int get() = entries.size

  fun contains(key: K): Boolean = entries.containsKey(key)

  fun snapshot(): List<Map.Entry<K, V>> = entries.entries.toList()

  /** Synchronizes membership for [key] given [needsTraits] and cached [inDynamic]; returns the updated `inDynamic` flag. */
  fun sync(key: K, value: V, needsTraits: Boolean, inDynamic: Boolean): Boolean {
    if (needsTraits) {
      if (!inDynamic) entries[key] = value
      return true
    }
    if (inDynamic) entries.remove(key)
    return false
  }

  /** Removes [key] when currently tracked and no longer needing traits; returns the updated `inDynamic` flag. */
  fun untrackIfIdle(key: K, needsTraits: Boolean, inDynamic: Boolean): Boolean {
    if (inDynamic && !needsTraits) {
      entries.remove(key)
      return false
    }
    return inDynamic
  }

  fun remove(key: K) {
    entries.remove(key)
  }
}
