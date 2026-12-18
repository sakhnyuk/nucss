// Repeating gradient optimizations (paint/Backgrounds.kt, paint/GradientCacheKey.kt):
// - flat segments of equal colors are not densified in Oklab/OKLCH (except polar `longer hue`),
// - repeating conic gradients carry a single-period plan (`ConicPeriod`) for AGSL / tile caching,
// - tile cache keys track every visual parameter and enforce `GRADIENT_CACHE_BYTES`.

package com.nucss.paint
import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNotNull
import kotlin.test.assertTrue

class RepeatingGradientTests {
  private fun srgb(r: Int, g: Int, b: Int, a: Int = 255) =
    ColorInSpace(ColorSpaceCode.SRGB, ColorMath.srgb8(r, g, b, a))

  private fun oklch(l: Double, c: Double, h: Double, a: Double = 1.0) =
    ColorInSpace(ColorSpaceCode.OKLCH, ColorChannels(l, c, h, alpha = a))

  private val red = srgb(255, 0, 0)
  private val blue = srgb(0, 0, 255)
  private val transparent = srgb(0, 0, 0, 0)

  @Test
  fun equalOklabAndOklchStopsAreNotDensified() {
    // Wallet weave / Boarding pass barcode pattern: hard bands in OKLCH + transparent, interpolated in OKLAB.
    val band = oklch(1.0, 0.0, 0.0, 0.06)
    val stops = listOf(
      GradientRamp.Stop(0.0, band),
      GradientRamp.Stop(0.25, band),
      GradientRamp.Stop(0.25, transparent),
      GradientRamp.Stop(1.0, transparent),
    )
    val oklab = GradientRamp.densified(stops, ColorSpaceCode.OKLAB, HueMethod.SHORTER)
    assertEquals(4, oklab.size, "flat OKLAB bands should keep 4 stops, got ${oklab.size}")

    val oklchRamp = GradientRamp.densified(stops, ColorSpaceCode.OKLCH, HueMethod.SHORTER)
    assertEquals(4, oklchRamp.size, "flat OKLCH bands should keep 4 stops, got ${oklchRamp.size}")

    // Repeating linear and radial plans keep 4 stops instead of 34.
    val tile = Frame(0f, 0f, 200f, 100f)
    val linear = GradientPlan.make(
      Layer(LayerImage.Linear(0f, 0f, 200f, 0f), repeating = true, tile = tile, space = ColorSpaceCode.OKLAB.code),
      stops, 200.0, 100.0,
    ) as? GradientPlan.Linear
    assertNotNull(linear)
    assertEquals(4, linear.colors.size)

    val radial = GradientPlan.make(
      Layer(LayerImage.Radial(0f, 0f, 100f, 100f), repeating = true, tile = tile, space = ColorSpaceCode.OKLAB.code),
      stops, 200.0, 100.0,
    ) as? GradientPlan.Radial
    assertNotNull(radial)
    assertEquals(4, radial.colors.size)
  }

  @Test
  fun smoothOklabAndLongerHueTransitionsStillDensify() {
    val smooth = GradientRamp.densified(
      listOf(GradientRamp.Stop(0.0, red), GradientRamp.Stop(1.0, blue)),
      ColorSpaceCode.OKLAB,
      HueMethod.SHORTER,
    )
    assertEquals(GradientRamp.SEGMENTS + 1, smooth.size)

    // In polar space with `longer hue`, equal chromatic colors sweep the full hue circle.
    val sameChromatic = oklch(0.65, 0.2, 30.0)
    val longer = GradientRamp.densified(
      listOf(GradientRamp.Stop(0.0, sameChromatic), GradientRamp.Stop(1.0, sameChromatic)),
      ColorSpaceCode.OKLCH,
      HueMethod.LONGER,
    )
    assertEquals(GradientRamp.SEGMENTS + 1, longer.size)
  }

  @Test
  fun repeatingConicCarriesSinglePeriodForIntegerFractionalAndNonDividingPeriods() {
    val tile = Frame(0f, 0f, 200f, 200f)
    // 1. Titanium 0.5deg/1deg in OKLAB (720 bands around 360deg -> 4 stops in 1 period)
    val p1 = 1.0 / 360.0
    val c1 = oklch(0.8, 0.005, 250.0)
    val c2 = oklch(0.72, 0.006, 250.0)
    val titanium = GradientPlan.make(
      Layer(LayerImage.Conic(260f, 100f, 0f), repeating = true, tile = tile, space = ColorSpaceCode.OKLAB.code),
      listOf(
        GradientRamp.Stop(0.0, c1),
        GradientRamp.Stop(p1 / 2, c1),
        GradientRamp.Stop(p1 / 2, c2),
        GradientRamp.Stop(p1, c2),
      ),
      200.0, 200.0,
    ) as? GradientPlan.Wedges
    assertNotNull(titanium)
    val tp = assertNotNull(titanium.period)
    assertTrue(abs(tp.first) < 1e-9)
    assertTrue(abs(tp.period - p1) < 1e-9)
    assertEquals(4, tp.positions.size)
    assertTrue(tp.fitsAgsl)

    // 2. Non-dividing 22deg period with `from 35deg` and non-zero first stop (5deg..27deg)
    val first = 5.0 / 360.0
    val p2 = 22.0 / 360.0
    val nonDiv = GradientPlan.make(
      Layer(LayerImage.Conic(100f, 100f, 35f), repeating = true, tile = tile),
      listOf(
        GradientRamp.Stop(first, red),
        GradientRamp.Stop(first + p2 / 2, red),
        GradientRamp.Stop(first + p2 / 2, blue),
        GradientRamp.Stop(first + p2, blue),
      ),
      200.0, 200.0,
    ) as? GradientPlan.Wedges
    assertNotNull(nonDiv)
    val np = assertNotNull(nonDiv.period)
    assertTrue(abs(np.first - first) < 1e-9)
    assertTrue(abs(np.period - p2) < 1e-9)
    assertEquals(listOf(0f, 0.5f, 0.5f, 1f), np.positions.toList())
    assertTrue(np.fitsAgsl)

    // 3. Smooth Oklab transition in one period (17 stops <= MAX_AGSL_STOPS = 32)
    val smoothConic = GradientPlan.make(
      Layer(LayerImage.Conic(100f, 100f, 0f), repeating = true, tile = tile, space = ColorSpaceCode.OKLAB.code),
      listOf(GradientRamp.Stop(0.0, oklch(0.65, 0.25, 30.0)), GradientRamp.Stop(30.0 / 360.0, oklch(0.65, 0.25, 250.0))),
      200.0, 200.0,
    ) as? GradientPlan.Wedges
    assertNotNull(smoothConic)
    val sp = assertNotNull(smoothConic.period)
    assertEquals(GradientRamp.SEGMENTS + 1, sp.positions.size)
    assertTrue(sp.fitsAgsl)
  }

  @Test
  fun gradientTileKeyTracksChangesAndRespectsByteBudget() {
    val period = ConicPeriod(
      first = 0.0,
      period = 1.0 / 360.0,
      positions = floatArrayOf(0f, 0.5f, 0.5f, 1f),
      colors = intArrayOf(0xFFFF0000.toInt(), 0xFFFF0000.toInt(), 0xFF0000FF.toInt(), 0xFF0000FF.toInt()),
      averageColor = 0xFF800080.toInt(),
    )
    val base = GradientTileKey.ofConic(990, 624, 2.8125f, 260.0, 100.0, 0.0, period)
    val same = GradientTileKey.ofConic(990, 624, 2.8125f, 260.0, 100.0, 0.0, period.copy(positions = period.positions.copyOf(), colors = period.colors.copyOf()))
    assertEquals(base, same)
    assertEquals(base.hashCode(), same.hashCode())
    // 990x624 ARGB_8888 = 2.47 MB: fits phone display budget (15.6 MB / 4 = 3.90 MB), exceeds 8 MB / 4 = 2.0 MB.
    val phoneBudget = gradientCacheBudget(1080, 2408)
    assertTrue(base.fitsBudget(phoneBudget))
    assertFalse(base.fitsCache)

    val smallTile = GradientTileKey.ofConic(600, 400, 2.0f, 100.0, 100.0, 0.0, period)
    assertTrue(smallTile.fitsCache)

    assertNotEquals(base, GradientTileKey.ofConic(991, 624, 2.8125f, 260.0, 100.0, 0.0, period))
    assertNotEquals(base, GradientTileKey.ofConic(990, 624, 2.8125f, 260.0, 100.0, 15.0, period))
    assertNotEquals(base, GradientTileKey.ofConic(990, 624, 3.0f, 260.0, 100.0, 0.0, period))

    // ConicShaderKey caches RuntimeShader by (scale, cx, cy, from, period).
    val shaderA = ConicShaderKey(2.8125f, 260.0, 100.0, 0.0, period)
    val shaderB = ConicShaderKey(2.8125f, 260.0, 100.0, 0.0, period.copy(positions = period.positions.copyOf(), colors = period.colors.copyOf()))
    assertEquals(shaderA, shaderB)
    assertEquals(shaderA.hashCode(), shaderB.hashCode())
    assertNotEquals(shaderA, ConicShaderKey(3.0f, 260.0, 100.0, 0.0, period))

    val huge = GradientTileKey.ofConic(1080, 2408, 2.8125f, 100.0, 100.0, 0.0, period)
    assertTrue(huge.bytes > gradientCacheMaxEntryBytes(phoneBudget))
    assertFalse(huge.fitsBudget(phoneBudget))
  }

  @Test
  fun backgroundLayerKeyTracksVisualParamsAndBudget() {
    val tile = Frame(0f, 0f, 200f, 100f)
    val layer = Layer(LayerImage.Linear(0f, 0f, 200f, 0f), repeating = true, tile = tile, blend = CssBlendMode.SOFT_LIGHT.code)
    val stops = listOf(listOf(GradientRamp.Stop(0.0, red), GradientRamp.Stop(0.25, blue)))
    val phoneBudget = gradientCacheBudget(1080, 2408)
    val tabletBudget = gradientCacheBudget(1600, 2560)
    val base = BackgroundLayerKey.of(
      widthPx = 990,
      heightPx = 624,
      density = 2.8125f,
      widths = listOf(0.0, 0.0, 0.0, 0.0),
      radii = List(4) { CornerRadius(18.0) },
      continuous = false,
      background = 0xFF112233.toInt(),
      layers = listOf(layer),
      layerStops = stops,
    )
    val same = BackgroundLayerKey.of(
      widthPx = 990,
      heightPx = 624,
      density = 2.8125f,
      widths = listOf(0.0, 0.0, 0.0, 0.0),
      radii = List(4) { CornerRadius(18.0) },
      continuous = false,
      background = 0xFF112233.toInt(),
      layers = listOf(layer),
      layerStops = stops,
    )
    assertEquals(base, same)
    assertEquals(base.hashCode(), same.hashCode())
    assertTrue(base.fitsBudget(phoneBudget))
    assertFalse(base.fitsCache)

    // Large tablet surface (1536x968 = 5.95 MB) fits tablet budget / 4 (6.14 MB), while full-screen (1080x2408 = 10.4 MB) does not fit phone budget / 4.
    val tabletCard = BackgroundLayerKey.of(1536, 968, 2.0f, listOf(0.0, 0.0, 0.0, 0.0), List(4) { CornerRadius(18.0) }, false, null, listOf(layer), stops)
    assertTrue(tabletCard.fitsBudget(tabletBudget))
    assertFalse(tabletCard.fitsBudget(phoneBudget))

    // Changing scheme-resolved background color or stop color invalidates key.
    val darkStops = listOf(listOf(GradientRamp.Stop(0.0, blue), GradientRamp.Stop(0.25, red)))
    assertNotEquals(
      base,
      BackgroundLayerKey.of(990, 624, 2.8125f, listOf(0.0, 0.0, 0.0, 0.0), List(4) { CornerRadius(18.0) }, false, 0xFF000000.toInt(), listOf(layer), stops),
    )
    assertNotEquals(
      base,
      BackgroundLayerKey.of(990, 624, 2.8125f, listOf(0.0, 0.0, 0.0, 0.0), List(4) { CornerRadius(18.0) }, false, 0xFF112233.toInt(), listOf(layer), darkStops),
    )
    val fullScreen = BackgroundLayerKey.of(1080, 2408, 2.8125f, listOf(0.0, 0.0, 0.0, 0.0), List(4) { CornerRadius(18.0) }, false, null, listOf(layer), stops)
    assertFalse(fullScreen.fitsBudget(phoneBudget))
    assertEquals(GRADIENT_CACHE_BYTES, gradientCacheBudget(720, 1280))
    assertEquals(24_576_000, gradientCacheBudget(1600, 2560))
    assertEquals(GRADIENT_CACHE_MAX_BYTES, gradientCacheBudget(2000, 3000))
    assertEquals(GRADIENT_CACHE_BYTES / 4, gradientCacheMaxEntryBytes(GRADIENT_CACHE_BYTES))
  }

  @Test
  fun shouldCacheBackgroundStackCoversMultiTileMultiLayerRepeatingAndBlends() {
    // 1. Multi-tile repeating stack (>= BACKGROUND_CACHE_TILE_THRESHOLD total tiles) caches under GradientCache + CacheStabilityGate.
    assertTrue(
      shouldCacheBackgroundStack(
        hasBox = true,
        hasImage = false,
        blends = false,
        layerCount = 11,
        hasRepeatingGradient = false,
        totalTileCount = 62,
      ),
    )

    // 2. Dense multi-layer gradient stack (>= BACKGROUND_CACHE_LAYER_THRESHOLD layers) caches.
    assertTrue(
      shouldCacheBackgroundStack(
        hasBox = true,
        hasImage = false,
        blends = false,
        layerCount = 4,
        hasRepeatingGradient = false,
        totalTileCount = 4,
      ),
    )

    // 3. Multi-layer repeating-gradient stacks cache into a single bitmap so mobile GPUs blit
    // one texture per scroll/transform frame instead of re-evaluating repeating shaders every frame.
    assertTrue(
      shouldCacheBackgroundStack(
        hasBox = true,
        hasImage = false,
        blends = false,
        layerCount = 3,
        hasRepeatingGradient = true,
        totalTileCount = 3,
      ),
    )

    // 4. Blended stacks always cache, while external url() image stacks never cache.
    assertTrue(
      shouldCacheBackgroundStack(
        hasBox = true,
        hasImage = false,
        blends = true,
        layerCount = 2,
        hasRepeatingGradient = false,
        totalTileCount = 2,
      ),
    )
    assertFalse(
      shouldCacheBackgroundStack(
        hasBox = true,
        hasImage = true,
        blends = false,
        layerCount = 11,
        hasRepeatingGradient = true,
        totalTileCount = 62,
      ),
    )

    // 5. Simple 1-2 layer non-repeating gradient without blends stays live on GPU.
    assertFalse(
      shouldCacheBackgroundStack(
        hasBox = true,
        hasImage = false,
        blends = false,
        layerCount = 2,
        hasRepeatingGradient = false,
        totalTileCount = 2,
      ),
    )
  }
}
